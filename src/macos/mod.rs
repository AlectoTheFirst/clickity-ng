//! macOS front end: a menu bar app, a listen-only event tap and the shared
//! audio engine.

mod app;
mod device;
mod latency;
mod settings;
mod tap;

use crate::pack;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

const USAGE: &str = "usage: clickity [PACK.zip] [--volume 0-200] [--check | --latency]";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pack: Option<PathBuf>,
    volume: Option<u32>,
    check: bool,
    latency: bool,
    help: bool,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--volume") => {
                let volume = args.next().and_then(|v| v.to_str()?.parse::<u32>().ok());
                let volume = volume.filter(|v| *v <= settings::MAX_VOLUME);
                parsed.volume = Some(volume.ok_or("volume must be between 0 and 200")?);
            }
            Some("--check") => parsed.check = true,
            Some("--latency") => parsed.latency = true,
            Some("-h" | "--help") => parsed.help = true,
            Some(flag) if flag.starts_with('-') => return Err(format!("unknown option {flag}")),
            _ => parsed.pack = Some(PathBuf::from(arg)),
        }
    }
    if (parsed.check || parsed.latency) && parsed.pack.is_none() {
        return Err("--check and --latency need a pack".into());
    }
    Ok(parsed)
}

/// Sets the QoS class of the calling thread to user-interactive.
pub fn set_qos_user_interactive() {
    // SAFETY: The call changes only the QoS class of the calling thread.
    let status = unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0)
    };
    if status != 0 {
        eprintln!("pthread_set_qos_class_self_np returned {status}");
    }
}

pub fn run() {
    let args = match parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("error: {error}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if args.help {
        return println!("{USAGE}");
    }
    if let (true, Some(path)) = (args.check || args.latency, &args.pack) {
        let pack = match pack::load(path) {
            Ok(pack) => Arc::new(pack),
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        };
        println!(
            "{}: {} keys, {} sounds, {} KB of audio in memory",
            pack.name,
            pack.defined_keys(),
            pack.clips.len(),
            pack.pcm_bytes() / 1024
        );
        if args.latency {
            latency::run(pack, args.volume);
        }
        return;
    }
    app::run(args);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(OsString::from))
    }

    #[test]
    fn parses_the_command_line() {
        assert_eq!(args(&[]), Ok(Args::default()));
        let parsed = args(&["pack.zip", "--volume", "120", "--check"]).unwrap();
        assert_eq!(parsed.pack, Some(PathBuf::from("pack.zip")));
        assert_eq!(parsed.volume, Some(120));
        assert!(parsed.check);
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(args(&["--volume", "201"]).is_err());
        assert!(args(&["--volume"]).is_err());
        assert!(args(&["--check"]).is_err());
        assert!(args(&["--grab"]).is_err());
    }
}
