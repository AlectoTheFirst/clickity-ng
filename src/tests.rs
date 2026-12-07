use crate::{keys, pack};
use std::path::PathBuf;

/// Loads every zip in $PACKS, else in assets/, and checks common keys.
#[test]
fn real_packs_load() {
    let dir = std::env::var_os("PACKS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    let mut count = 0;
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        if !e
            .path()
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
        {
            continue;
        }
        let p = pack::load(&e.path()).unwrap_or_else(|x| panic!("{:?}: {x}", e.path()));
        for n in ["KeyA", "Space", "Enter", "Backspace", "ArrowUp"] {
            let c = p
                .pick(keys::from_name(n).unwrap(), true, 1)
                .unwrap_or_else(|| panic!("{:?} {n}", e.path()));
            assert!(
                p.clips[c as usize].data.iter().any(|s| *s != 0),
                "{:?} {n} is silent",
                e.path()
            );
        }
        println!(
            "{:<28} keys {:3} clips {:3} pcm {:5} KB",
            e.file_name().to_string_lossy(),
            p.defined_keys(),
            p.clips.len(),
            p.pcm_bytes() / 1024
        );
        count += 1;
    }
    assert!(count > 0, "no .zip in {dir:?}");
}

#[test]
fn key_codes_agree() {
    for (code, name) in [
        (30, "KeyA"),
        (57, "Space"),
        (3612, "NumpadEnter"),
        (57416, "ArrowUp"),
        (61000, "ArrowUp"),
        (3675, "MetaLeft"),
        (87, "F11"),
    ] {
        assert_eq!(keys::from_iohook(code), keys::from_name(name), "{name}");
    }
}

#[test]
fn bad_input_is_an_error() {
    let f = std::env::temp_dir().join("keythock-bad.zip");
    std::fs::write(&f, b"not a zip").unwrap();
    assert!(pack::load(&f).is_err());
}
