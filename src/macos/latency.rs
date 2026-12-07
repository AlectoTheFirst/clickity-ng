//! `clickity PACK.zip --latency` measures the time from a key event to the
//! first sample of its sound in the output buffer. It sends key events to
//! the audio thread directly, so it needs no keyboard permission.

use crate::audio::{self, Msg, Options, LATENCY_US, PAUSE_AFTER, VOLUME};
use crate::keys;
use crate::pack::Pack;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

/// The longest wait for a sound. A key without a sound in this time counts as silent.
const SOUND_WAIT: Duration = Duration::from_secs(1);

pub fn run(pack: Arc<Pack>, volume: Option<u32>) {
    if let Some(volume) = volume {
        VOLUME.store(volume, Ordering::Relaxed);
    }
    let tail = pack
        .clips
        .iter()
        .map(|c| Duration::from_secs_f64(c.data.len() as f64 / c.channels as f64 / c.rate as f64))
        .max()
        .unwrap_or_default();
    let (audio, mut keys) = audio::start(Options {
        keep_open: true,
        thread_setup: super::set_qos_user_interactive,
    });
    audio.send(Msg::Load(pack));
    let key = keys::from_name("KeyA").expect("KeyA has a slot");
    let cases = [
        ("running", Duration::from_millis(150), 20),
        ("paused", tail + PAUSE_AFTER + Duration::from_secs(1), 10),
        ("idle 5 s", Duration::from_secs(5), 5),
        ("idle 32 s", Duration::from_secs(32), 3),
    ];
    for (name, gap, count) in cases {
        // A key before the first gap puts the stream in the state of the case.
        keys.send(key, true);
        sleep(SOUND_WAIT);
        keys.send(key, false);
        let mut micros = Vec::with_capacity(count);
        for _ in 0..count {
            sleep(gap);
            LATENCY_US.store(0, Ordering::Relaxed);
            keys.send(key, true);
            micros.push(wait_for_sound());
            sleep(Duration::from_millis(100));
            keys.send(key, false);
        }
        let silent = micros.iter().filter(|m| **m == 0).count();
        micros.retain(|m| *m != 0);
        micros.sort_unstable();
        let ms = |m: u32| f64::from(m) / 1000.0;
        match (micros.get(micros.len() / 2), micros.last()) {
            (Some(p50), Some(max)) => println!(
                "{name}: p50 {:.2} ms, max {:.2} ms, {} keys, {silent} without sound",
                ms(*p50),
                ms(*max),
                micros.len()
            ),
            _ => println!("{name}: no sound for {silent} keys"),
        }
    }
}

/// Returns `LATENCY_US` when it is set, or 0 after `SOUND_WAIT`.
fn wait_for_sound() -> u32 {
    let start = std::time::Instant::now();
    while start.elapsed() < SOUND_WAIT {
        let micros = LATENCY_US.load(Ordering::Relaxed);
        if micros != 0 {
            return micros;
        }
        sleep(Duration::from_millis(1));
    }
    0
}
