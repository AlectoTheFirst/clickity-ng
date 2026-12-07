//! Watches the default output device of CoreAudio. A cpal stream stays on
//! the device that it opened, so a new default device needs a new stream.

use crate::audio::{Audio, Msg};
use coreaudio_sys::{
    kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, AudioObjectAddPropertyListener,
    AudioObjectID, AudioObjectPropertyAddress, OSStatus,
};
use std::ffi::c_void;
use std::fmt;

#[derive(Debug)]
pub struct OsError {
    pub call: &'static str,
    pub status: OSStatus,
}

impl fmt::Display for OsError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} returned OSStatus {}", self.call, self.status)
    }
}

/// Runs on a CoreAudio notification thread. It can allocate.
unsafe extern "C" fn listener(
    _object: AudioObjectID,
    _count: u32,
    _addresses: *const AudioObjectPropertyAddress,
    client_data: *mut c_void,
) -> OSStatus {
    // SAFETY: `client_data` is the `Audio` that `watch_default_output` leaks
    // for the life of the process. `Audio` is `Sync`.
    let audio = unsafe { &*client_data.cast::<Audio>() };
    audio.send(Msg::DeviceChanged);
    0
}

/// Sends `Msg::DeviceChanged` to `audio` each time the default output
/// device changes. Runs on the main thread.
pub fn watch_default_output(audio: Audio) -> Result<(), OsError> {
    let address = AudioObjectPropertyAddress {
        mSelector: kAudioHardwarePropertyDefaultOutputDevice,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let client_data = Box::into_raw(Box::new(audio));
    // SAFETY: `address` is valid for the call, and CoreAudio copies it.
    // `client_data` stays valid for the rest of the process.
    let status = unsafe {
        AudioObjectAddPropertyListener(
            kAudioObjectSystemObject,
            &address,
            Some(listener),
            client_data.cast(),
        )
    };
    if status != 0 {
        // SAFETY: CoreAudio did not keep `client_data`.
        drop(unsafe { Box::from_raw(client_data) });
        return Err(OsError {
            call: "AudioObjectAddPropertyListener",
            status,
        });
    }
    Ok(())
}
