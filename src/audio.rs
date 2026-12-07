//! Mixing and the output stream. The stream is paused as soon as nothing is
//! playing, and closed after a while, so an idle keyboard costs no CPU.

use crate::pack::Pack;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::Arc;
use std::time::Duration;

const VOICES: usize = 24;
const PAUSE_AFTER: Duration = Duration::from_millis(1500); // after the last sound ends
const CLOSE_AFTER: Duration = Duration::from_secs(30); // also picks up a new default device

pub static VOLUME: AtomicU32 = AtomicU32::new(70); // percent

pub enum Msg {
    Key { key: u8, pressed: bool },
    Load(Arc<Pack>),
}

#[derive(Clone, Copy)]
struct Voice {
    clip: u16,
    pos: u64, // frame position, 32.32 fixed point
}

struct Mixer {
    pack: Arc<Pack>,
    incoming: Receiver<u16>,
    voices: [Option<Voice>; VOICES],
    out_rate: u32,
    out_channels: usize,
}

impl Mixer {
    /// Runs on the audio thread: no locks, no allocation.
    fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T]) {
        while let Ok(clip) = self.incoming.try_recv() {
            // Use a free voice, else replace the one that has played longest.
            let slot = self
                .voices
                .iter()
                .position(Option::is_none)
                .unwrap_or_else(|| {
                    (0..VOICES)
                        .max_by_key(|&i| self.voices[i].map_or(0, |v| v.pos))
                        .unwrap_or(0)
                });
            self.voices[slot] = Some(Voice { clip, pos: 0 });
        }
        let gain = VOLUME.load(Ordering::Relaxed) as f32 / 100.0 / 32768.0;
        for frame in out.chunks_mut(self.out_channels) {
            let (mut left, mut right) = (0f32, 0f32);
            for slot in &mut self.voices {
                let Some(v) = slot else { continue };
                let clip = &self.pack.clips[v.clip as usize];
                let ch = clip.channels as usize;
                let frames = clip.data.len() / ch;
                let i = (v.pos >> 32) as usize;
                if i >= frames {
                    *slot = None;
                    continue;
                }
                let t = (v.pos as u32) as f32 / 4294967296.0;
                let next = (i + 1).min(frames - 1);
                let at = |f: usize, c: usize| clip.data[f * ch + c] as f32;
                let l = at(i, 0) + (at(next, 0) - at(i, 0)) * t;
                let r = if ch == 2 {
                    at(i, 1) + (at(next, 1) - at(i, 1)) * t
                } else {
                    l
                };
                left += l;
                right += r;
                v.pos += ((clip.rate as u64) << 32) / self.out_rate as u64;
            }
            let (l, r) = (
                (left * gain).clamp(-1.0, 1.0),
                (right * gain).clamp(-1.0, 1.0),
            );
            if frame.len() == 1 {
                frame[0] = T::from_sample((l + r) * 0.5);
            } else {
                for (c, s) in frame.iter_mut().enumerate() {
                    *s = T::from_sample(match c {
                        0 => l,
                        1 => r,
                        _ => 0.0,
                    });
                }
            }
        }
    }
}

struct Output {
    stream: cpal::Stream,
    play: SyncSender<u16>,
    broken: Arc<AtomicBool>,
    paused: bool,
}

fn open(pack: Arc<Pack>) -> Result<Output, String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    let (play, incoming) = mpsc::sync_channel(64);
    let broken = Arc::new(AtomicBool::new(false));
    let mixer = Mixer {
        pack,
        incoming,
        voices: [None; VOICES],
        out_rate: config.sample_rate.0,
        out_channels: config.channels as usize,
    };
    fn build<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut mixer: Mixer,
        broken: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, String> {
        device
            .build_output_stream(
                config,
                move |out: &mut [T], _: &cpal::OutputCallbackInfo| mixer.fill(out),
                move |_| broken.store(true, Ordering::Relaxed),
                None,
            )
            .map_err(|e| e.to_string())
    }
    use cpal::SampleFormat as F;
    let stream = match supported.sample_format() {
        F::F32 => build::<f32>(&device, &config, mixer, broken.clone()),
        F::I16 => build::<i16>(&device, &config, mixer, broken.clone()),
        F::U16 => build::<u16>(&device, &config, mixer, broken.clone()),
        F::I32 => build::<i32>(&device, &config, mixer, broken.clone()),
        other => Err(format!("unsupported sample format {other}")),
    }?;
    Ok(Output {
        stream,
        play,
        broken,
        paused: false,
    })
}

fn run(inbox: Receiver<Msg>) {
    let mut pack: Option<Arc<Pack>> = None;
    let mut output: Option<Output> = None;
    let mut random = 0x2545_F491u32;
    let mut tail = Duration::ZERO; // longest clip in the pack
    loop {
        // With no stream open this blocks until a key arrives.
        let wait = output.as_ref().map(|o| {
            if o.paused {
                CLOSE_AFTER
            } else {
                tail + PAUSE_AFTER
            }
        });
        let msg = match wait {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(d) => inbox.recv_timeout(d),
        };
        match msg {
            Ok(Msg::Load(new)) => {
                output = None;
                tail = new
                    .clips
                    .iter()
                    .map(|c| {
                        Duration::from_secs_f64(
                            c.data.len() as f64 / c.channels as f64 / c.rate as f64,
                        )
                    })
                    .max()
                    .unwrap_or_default();
                pack = Some(new);
            }
            Ok(Msg::Key { key, pressed }) => {
                let Some(p) = &pack else { continue };
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                let Some(clip) = p.pick(key, pressed, random as usize) else {
                    continue;
                };
                if output
                    .as_ref()
                    .is_some_and(|o| o.broken.load(Ordering::Relaxed))
                {
                    output = None;
                }
                if output.is_none() {
                    match open(p.clone()) {
                        Ok(o) => output = Some(o),
                        Err(e) => eprintln!("audio: {e}"),
                    }
                }
                if let Some(o) = &mut output {
                    let _ = o.play.try_send(clip);
                    if o.stream.play().is_err() {
                        output = None;
                    } else {
                        o.paused = false;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => match &mut output {
                // Some drivers cannot pause; close the stream for those.
                Some(o) if !o.paused && o.stream.pause().is_ok() => o.paused = true,
                _ => output = None,
            },
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

pub fn start() -> Sender<Msg> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("audio".into())
        .stack_size(256 * 1024)
        .spawn(move || run(rx))
        .expect("cannot start the audio thread");
    tx
}
