//! The saved settings in `~/Library/Application Support/Clickity/settings.txt`.
//! One `name=value` pair on each line.

use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const MAX_VOLUME: u32 = 200;
const DEFAULT_VOLUME: u32 = 70;
const FILE: &str = "settings.txt";
/// The file that the old launcher script wrote. It holds only the pack path.
const LAUNCHER_FILE: &str = "pack-path";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub pack: Option<PathBuf>,
    pub volume: u32,
    pub muted: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pack: None,
            volume: DEFAULT_VOLUME,
            muted: false,
        }
    }
}

impl Settings {
    /// Unknown names and bad values keep their defaults.
    pub fn parse(text: &[u8]) -> Settings {
        let mut settings = Settings::default();
        for line in text.split(|b| *b == b'\n') {
            let Some(eq) = line.iter().position(|b| *b == b'=') else {
                continue;
            };
            let (name, value) = (&line[..eq], &line[eq + 1..]);
            match name {
                b"pack" if !value.is_empty() => {
                    settings.pack = Some(PathBuf::from(OsStr::from_bytes(value)));
                }
                b"volume" => {
                    if let Some(v) = std::str::from_utf8(value)
                        .ok()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|v| *v <= MAX_VOLUME)
                    {
                        settings.volume = v;
                    }
                }
                b"muted" => settings.muted = value == b"true",
                _ => {}
            }
        }
        settings
    }

    /// Fails if the pack path holds a line break.
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        if let Some(pack) = &self.pack {
            let bytes = pack.as_os_str().as_bytes();
            if bytes.contains(&b'\n') {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the pack path holds a line break",
                ));
            }
            out.extend_from_slice(b"pack=");
            out.extend_from_slice(bytes);
            out.push(b'\n');
        }
        out.extend_from_slice(format!("volume={}\nmuted={}\n", self.volume, self.muted).as_bytes());
        Ok(out)
    }

    /// Reads `dir/settings.txt`, else the pack path from `dir/pack-path`.
    pub fn load(dir: &Path) -> Settings {
        if let Ok(text) = std::fs::read(dir.join(FILE)) {
            return Settings::parse(&text);
        }
        let pack = std::fs::read(dir.join(LAUNCHER_FILE))
            .ok()
            .filter(|p| !p.is_empty() && !p.contains(&b'\n'))
            .map(|p| PathBuf::from(OsStr::from_bytes(&p)));
        Settings {
            pack,
            ..Settings::default()
        }
    }

    /// Writes a temporary file and renames it over `dir/settings.txt`.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let bytes = self.to_bytes()?;
        std::fs::create_dir_all(dir)?;
        let temp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, dir.join(FILE))
    }

    /// The volume for the mixer, in percent.
    pub fn effective_volume(&self) -> u32 {
        if self.muted {
            0
        } else {
            self.volume
        }
    }
}

/// `~/Library/Application Support/Clickity`.
pub fn dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(PathBuf::from(home).join("Library/Application Support/Clickity"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let settings = Settings {
            pack: Some(PathBuf::from("/Users/a/Packs/Cream y=1.zip")),
            volume: 150,
            muted: true,
        };
        let bytes = settings.to_bytes().unwrap();
        assert_eq!(Settings::parse(&bytes), settings);
    }

    #[test]
    fn bad_values_keep_defaults() {
        let parsed = Settings::parse(b"volume=900\nmuted=yes\npack=\nnoise\nother=1\n");
        assert_eq!(parsed, Settings::default());
    }

    #[test]
    fn line_break_in_path_is_an_error() {
        let settings = Settings {
            pack: Some(PathBuf::from("/tmp/a\nb.zip")),
            ..Settings::default()
        };
        assert!(settings.to_bytes().is_err());
    }

    #[test]
    fn mute_sets_volume_to_zero() {
        let mut settings = Settings::default();
        assert_eq!(settings.effective_volume(), DEFAULT_VOLUME);
        settings.muted = true;
        assert_eq!(settings.effective_volume(), 0);
    }

    #[test]
    fn save_and_load_and_launcher_file() {
        let dir = std::env::temp_dir().join(format!("clickity-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(dir.join(LAUNCHER_FILE), b"/Users/a/pack.zip").unwrap();
        let from_launcher = Settings::load(&dir);
        assert_eq!(from_launcher.pack, Some(PathBuf::from("/Users/a/pack.zip")));
        assert_eq!(from_launcher.volume, DEFAULT_VOLUME);

        let settings = Settings {
            pack: Some(PathBuf::from("/Users/a/other.zip")),
            volume: 25,
            muted: false,
        };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
