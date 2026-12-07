//! Mixing and the output stream. The stream is paused as soon as nothing is
//! playing, so an idle keyboard costs no CPU.
//!
//! Threads:
//! - The keyboard thread of the front end calls [`Keys::send`].
//! - The "audio" control thread runs [`run`]. It opens, starts, pauses and
//!   closes the stream, and turns key events into clips.
//! - The render thread of the audio driver runs [`Mixer::fill`].

use crate::pack::Pack;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

const VOICES: usize = 24;
const KEY_QUEUE: usize = 256;
const CLIP_QUEUE: usize = 64;
/// The time from the end of the last sound to the pause of the stream.
pub const PAUSE_AFTER: Duration = Duration::from_millis(1500);
/// The time from the pause to the close of the stream, if `keep_open` is false.
const CLOSE_AFTER: Duration = Duration::from_secs(30);

pub static VOLUME: AtomicU32 = AtomicU32::new(70); // percent
/// The time from the latest key event to the first sample of its sound in
/// the output buffer, in microseconds.
pub static LATENCY_US: AtomicU32 = AtomicU32::new(0);

pub enum Msg {
    Load(Arc<Pack>),
    /// The default output device changed. Only the macOS front end sends it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    DeviceChanged,
}

pub struct Options {
    /// If true, the stream opens when a pack loads and stays open while it
    /// is paused. A device change or a stream error opens a new stream. If
    /// false, the stream opens at the first key and closes after
    /// `CLOSE_AFTER` in the paused state.
    pub keep_open: bool,
    /// Runs first on the audio control thread.
    pub thread_setup: fn(),
}

#[derive(Clone, Copy)]
struct KeyEvent {
    key: u8,
    pressed: bool,
    at: Instant,
}

/// The producer end of the key queue. Only one thread owns it.
pub struct Keys {
    queue: rtrb::Producer<KeyEvent>,
    audio: Thread,
}

impl Keys {
    /// Pushes a key event to a wait-free queue and wakes the audio control
    /// thread. It does not allocate or lock. The wake is a syscall only if
    /// the control thread sleeps. A full queue drops the event.
    pub fn send(&mut self, key: u8, pressed: bool) {
        let event = KeyEvent {
            key,
            pressed,
            at: Instant::now(),
        };
        if self.queue.push(event).is_ok() {
            self.audio.unpark();
        }
    }
}

/// The control handle of the audio thread. Any thread can use it.
#[derive(Clone)]
pub struct Audio {
    inbox: Sender<Msg>,
    thread: Thread,
}

impl Audio {
    pub fn send(&self, msg: Msg) {
        if self.inbox.send(msg).is_ok() {
            self.thread.unpark();
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    clip: u16,
    pos: u64, // frame position, 32.32 fixed point
}

struct Mixer {
    pack: Arc<Pack>,
    incoming: rtrb::Consumer<(u16, Instant)>,
    voices: [Option<Voice>; VOICES],
    out_rate: u32,
    out_channels: usize,
}

impl Mixer {
    /// Runs on the render thread: no locks, no allocation, no syscalls.
    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        out: &mut [T],
        info: &cpal::OutputCallbackInfo,
    ) {
        let mut started = None;
        while let Ok((clip, at)) = self.incoming.pop() {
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
            started = Some(at);
        }
        if let Some(at) = started {
            // A new voice starts at the first frame of this buffer.
            // `Instant::now` reads the commpage clock on macOS and the vDSO
            // clock on Linux.
            let stamp = info.timestamp();
            let ahead = stamp
                .playback
                .duration_since(&stamp.callback)
                .unwrap_or_default();
            let latency = at.elapsed() + ahead;
            let micros = u32::try_from(latency.as_micros()).unwrap_or(u32::MAX);
            LATENCY_US.store(micros, Ordering::Relaxed);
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
    play: rtrb::Producer<(u16, Instant)>,
    broken: Arc<AtomicBool>,
    paused: bool,
}

/// Opens a stream on the default output device. cpal starts the stream.
/// Runs on the audio control thread.
fn open(pack: Arc<Pack>) -> Result<Output, String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    let (play, incoming) = rtrb::RingBuffer::new(CLIP_QUEUE);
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
        let control = thread::current();
        device
            .build_output_stream(
                config,
                move |out: &mut [T], info: &cpal::OutputCallbackInfo| mixer.fill(out, info),
                // Runs on a driver notification thread.
                move |_| {
                    broken.store(true, Ordering::Release);
                    control.unpark();
                },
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

/// Opens a stream and pauses it at once, so that the next key only starts it.
fn open_paused(pack: Arc<Pack>) -> Option<Output> {
    match open(pack) {
        Ok(mut output) if output.stream.pause().is_ok() => {
            output.paused = true;
            Some(output)
        }
        Ok(_) => None,
        Err(e) => {
            eprintln!("audio: {e}");
            None
        }
    }
}

/// The audio control thread.
fn run(inbox: Receiver<Msg>, mut keys: rtrb::Consumer<KeyEvent>, options: Options) {
    (options.thread_setup)();
    let keep_open = options.keep_open;
    let mut pack: Option<Arc<Pack>> = None;
    let mut output: Option<Output> = None;
    let mut random = 0x2545_F491u32;
    let mut tail = Duration::ZERO; // longest clip in the pack
    let mut deadline: Option<Instant> = None;
    loop {
        // With no deadline this sleeps until a key or a message arrives.
        match deadline {
            None => thread::park(),
            Some(d) => thread::park_timeout(d.saturating_duration_since(Instant::now())),
        }

        let mut reopen = false;
        loop {
            match inbox.try_recv() {
                Ok(Msg::Load(new)) => {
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
                    output = None;
                    deadline = None;
                    reopen = keep_open;
                }
                Ok(Msg::DeviceChanged) => {
                    output = None;
                    deadline = None;
                    reopen = keep_open;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if output
            .as_ref()
            .is_some_and(|o| o.broken.load(Ordering::Acquire))
        {
            output = None;
            deadline = None;
            reopen = keep_open;
        }
        if reopen {
            output = pack.clone().and_then(open_paused);
        }

        while let Ok(event) = keys.pop() {
            if VOLUME.load(Ordering::Relaxed) == 0 {
                continue;
            }
            let Some(p) = &pack else { continue };
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            let Some(clip) = p.pick(event.key, event.pressed, random as usize) else {
                continue;
            };
            if output.is_none() {
                match open(p.clone()) {
                    Ok(o) => output = Some(o),
                    Err(e) => eprintln!("audio: {e}"),
                }
            }
            let Some(o) = &mut output else { continue };
            let _ = o.play.push((clip, event.at));
            if o.paused {
                if o.stream.play().is_err() {
                    output = None;
                    continue;
                }
                o.paused = false;
            }
            deadline = Some(Instant::now() + tail + PAUSE_AFTER);
        }

        if deadline.is_some_and(|d| Instant::now() >= d) {
            deadline = match &mut output {
                Some(o) if !o.paused && o.stream.pause().is_ok() => {
                    o.paused = true;
                    (!keep_open).then(|| Instant::now() + CLOSE_AFTER)
                }
                // A paused stream after CLOSE_AFTER, or a driver that cannot pause.
                _ => {
                    output = None;
                    None
                }
            };
        }
    }
}

/// Starts the audio control thread.
pub fn start(options: Options) -> (Audio, Keys) {
    let (inbox_tx, inbox_rx) = mpsc::channel();
    let (key_tx, key_rx) = rtrb::RingBuffer::new(KEY_QUEUE);
    let handle = thread::Builder::new()
        .name("audio".into())
        .stack_size(256 * 1024)
        .spawn(move || run(inbox_rx, key_rx, options))
        .expect("cannot start the audio thread");
    let thread = handle.thread().clone();
    let audio = Audio {
        inbox: inbox_tx,
        thread: thread.clone(),
    };
    let keys = Keys {
        queue: key_tx,
        audio: thread,
    };
    (audio, keys)
}
