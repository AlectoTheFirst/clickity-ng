//! Keyboard capture with a listen-only Quartz event tap. A listen-only tap
//! needs the Input Monitoring permission and does not delay key events.
//!
//! The tap runs on the "keys" thread with QoS user-interactive. The callback
//! does not allocate, lock or send Objective-C messages. It pushes to the
//! wait-free key queue of [`Keys`].

use crate::audio::Keys;
use crate::keys;
use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGPreflightListenEventAccess,
    CGRequestListenEventAccess,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc;

const KVK_CAPS_LOCK: i64 = 0x39;

// Device-dependent modifier bits of CGEventFlags, from IOKit/hidsystem/IOLLEvent.h.
const NX_DEVICELCTLKEYMASK: u64 = 0x0000_0001;
const NX_DEVICELSHIFTKEYMASK: u64 = 0x0000_0002;
const NX_DEVICERSHIFTKEYMASK: u64 = 0x0000_0004;
const NX_DEVICELCMDKEYMASK: u64 = 0x0000_0008;
const NX_DEVICERCMDKEYMASK: u64 = 0x0000_0010;
const NX_DEVICELALTKEYMASK: u64 = 0x0000_0020;
const NX_DEVICERALTKEYMASK: u64 = 0x0000_0040;
const NX_DEVICERCTLKEYMASK: u64 = 0x0000_2000;
const DEVICE_MODIFIER_BITS: u64 = NX_DEVICELCTLKEYMASK
    | NX_DEVICELSHIFTKEYMASK
    | NX_DEVICERSHIFTKEYMASK
    | NX_DEVICELCMDKEYMASK
    | NX_DEVICERCMDKEYMASK
    | NX_DEVICELALTKEYMASK
    | NX_DEVICERALTKEYMASK
    | NX_DEVICERCTLKEYMASK;

/// True if the process has the Input Monitoring permission.
pub fn has_permission() -> bool {
    CGPreflightListenEventAccess()
}

/// Shows the Input Monitoring prompt if macOS did not show it before.
pub fn request_permission() {
    CGRequestListenEventAccess();
}

/// Maps a macOS virtual key code (`kVK_*` in HIToolbox/Events.h) to a key slot.
pub fn sound_key(keycode: i64) -> Option<u8> {
    keys::from_name(key_name(keycode)?)
}

/// The `KeyboardEvent.code` name of a macOS virtual key code.
fn key_name(keycode: i64) -> Option<&'static str> {
    Some(match keycode {
        0x00 => "KeyA",
        0x01 => "KeyS",
        0x02 => "KeyD",
        0x03 => "KeyF",
        0x04 => "KeyH",
        0x05 => "KeyG",
        0x06 => "KeyZ",
        0x07 => "KeyX",
        0x08 => "KeyC",
        0x09 => "KeyV",
        0x0A => "IntlBackslash", // kVK_ISO_Section
        0x0B => "KeyB",
        0x0C => "KeyQ",
        0x0D => "KeyW",
        0x0E => "KeyE",
        0x0F => "KeyR",
        0x10 => "KeyY",
        0x11 => "KeyT",
        0x12 => "Digit1",
        0x13 => "Digit2",
        0x14 => "Digit3",
        0x15 => "Digit4",
        0x16 => "Digit6",
        0x17 => "Digit5",
        0x18 => "Equal",
        0x19 => "Digit9",
        0x1A => "Digit7",
        0x1B => "Minus",
        0x1C => "Digit8",
        0x1D => "Digit0",
        0x1E => "BracketRight",
        0x1F => "KeyO",
        0x20 => "KeyU",
        0x21 => "BracketLeft",
        0x22 => "KeyI",
        0x23 => "KeyP",
        0x24 => "Enter",
        0x25 => "KeyL",
        0x26 => "KeyJ",
        0x27 => "Quote",
        0x28 => "KeyK",
        0x29 => "Semicolon",
        0x2A => "Backslash",
        0x2B => "Comma",
        0x2C => "Slash",
        0x2D => "KeyN",
        0x2E => "KeyM",
        0x2F => "Period",
        0x30 => "Tab",
        0x31 => "Space",
        0x32 => "Backquote",
        0x33 => "Backspace", // kVK_Delete
        0x35 => "Escape",
        0x36 => "MetaRight",
        0x37 => "MetaLeft",
        0x38 => "ShiftLeft",
        0x39 => "CapsLock",
        0x3A => "AltLeft",
        0x3B => "ControlLeft",
        0x3C => "ShiftRight",
        0x3D => "AltRight",
        0x3E => "ControlRight",
        0x41 => "NumpadDecimal",
        0x43 => "NumpadMultiply",
        0x45 => "NumpadAdd",
        0x47 => "NumLock", // kVK_ANSI_KeypadClear
        0x4B => "NumpadDivide",
        0x4C => "NumpadEnter",
        0x4E => "NumpadSubtract",
        0x52 => "Numpad0",
        0x53 => "Numpad1",
        0x54 => "Numpad2",
        0x55 => "Numpad3",
        0x56 => "Numpad4",
        0x57 => "Numpad5",
        0x58 => "Numpad6",
        0x59 => "Numpad7",
        0x5B => "Numpad8",
        0x5C => "Numpad9",
        0x60 => "F5",
        0x61 => "F6",
        0x62 => "F7",
        0x63 => "F3",
        0x64 => "F8",
        0x65 => "F9",
        0x67 => "F11",
        0x6D => "F10",
        0x6E => "ContextMenu",
        0x6F => "F12",
        0x72 => "Insert", // kVK_Help
        0x73 => "Home",
        0x74 => "PageUp",
        0x75 => "Delete", // kVK_ForwardDelete
        0x76 => "F4",
        0x77 => "End",
        0x78 => "F2",
        0x79 => "PageDown",
        0x7A => "F1",
        0x7B => "ArrowLeft",
        0x7C => "ArrowRight",
        0x7D => "ArrowDown",
        0x7E => "ArrowUp",
        _ => return None,
    })
}

/// For a FlagsChanged event of the modifier key `keycode`, returns true if
/// the key is down. Returns `None` for other keys. Events without
/// device-dependent bits use the generic modifier bit.
pub fn modifier_down(keycode: i64, flags: u64) -> Option<bool> {
    let (device, generic) = match keycode {
        0x38 => (NX_DEVICELSHIFTKEYMASK, CGEventFlags::MaskShift),
        0x3C => (NX_DEVICERSHIFTKEYMASK, CGEventFlags::MaskShift),
        0x3B => (NX_DEVICELCTLKEYMASK, CGEventFlags::MaskControl),
        0x3E => (NX_DEVICERCTLKEYMASK, CGEventFlags::MaskControl),
        0x3A => (NX_DEVICELALTKEYMASK, CGEventFlags::MaskAlternate),
        0x3D => (NX_DEVICERALTKEYMASK, CGEventFlags::MaskAlternate),
        0x37 => (NX_DEVICELCMDKEYMASK, CGEventFlags::MaskCommand),
        0x36 => (NX_DEVICERCMDKEYMASK, CGEventFlags::MaskCommand),
        _ => return None,
    };
    Some(if flags & DEVICE_MODIFIER_BITS != 0 {
        flags & device != 0
    } else {
        flags & generic.bits() != 0
    })
}

/// The state of the "keys" thread. The callback gets it as `user_info`.
struct State {
    keys: Keys,
    held: [bool; keys::SLOTS],
    port: Option<CFRetained<CFMachPort>>,
}

impl State {
    /// Sends a press or a release. A press of a key that is already down is
    /// an auto-repeat and makes no sound.
    fn key(&mut self, slot: u8, pressed: bool) {
        let was_down = std::mem::replace(&mut self.held[slot as usize], pressed);
        if !(was_down && pressed) {
            self.keys.send(slot, pressed);
        }
    }

    /// Enables the tap again after macOS disabled it.
    fn enable_again(&mut self) {
        if let Some(port) = &self.port {
            CGEvent::tap_enable(port, true);
        }
        // Releases while the tap was off are lost.
        self.held = [false; keys::SLOTS];
    }

    fn handle(&mut self, kind: CGEventType, event: &CGEvent) {
        let keycode = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
        if kind == CGEventType::KeyDown || kind == CGEventType::KeyUp {
            let pressed = kind == CGEventType::KeyDown;
            let repeat =
                CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventAutorepeat);
            if pressed && repeat != 0 {
                return;
            }
            if let Some(slot) = sound_key(keycode) {
                self.key(slot, pressed);
            }
        } else if kind == CGEventType::FlagsChanged {
            let Some(slot) = sound_key(keycode) else {
                return;
            };
            if keycode == KVK_CAPS_LOCK {
                // macOS sends one FlagsChanged event for each press of Caps Lock.
                self.key(slot, true);
                self.key(slot, false);
            } else if let Some(down) = modifier_down(keycode, CGEvent::flags(Some(event)).bits()) {
                self.key(slot, down);
            }
        }
    }
}

/// Runs on the "keys" thread for each event of the tap.
unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `user_info` is the `State` that `run` leaks for the life of the
    // run loop. The run loop calls this function only on the "keys" thread,
    // so no other reference to the `State` exists during the call.
    let state = unsafe { &mut *user_info.cast::<State>() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        state.enable_again();
    } else {
        // SAFETY: For keyboard events the tap passes an event that is valid
        // for the duration of the call.
        state.handle(kind, unsafe { event.as_ref() });
    }
    event.as_ptr()
}

/// Starts the "keys" thread. Returns `keys` if macOS refuses the event tap,
/// which happens without the Input Monitoring permission.
pub fn start(keys: Keys) -> Result<(), Keys> {
    let (done_tx, done_rx) = mpsc::channel();
    let (keys_tx, keys_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("keys".into())
        .stack_size(128 * 1024)
        .spawn(move || run(keys, done_tx, keys_tx))
        .expect("cannot start the keys thread");
    match done_rx.recv() {
        Ok(true) => Ok(()),
        _ => Err(keys_rx
            .recv()
            .expect("the keys thread returns the key queue")),
    }
}

/// The body of the "keys" thread. Sends true on `done` and runs the run loop
/// for the rest of the process, or sends false and returns `keys` on `back`.
fn run(keys: Keys, done: mpsc::Sender<bool>, back: mpsc::Sender<Keys>) {
    super::set_qos_user_interactive();
    let state = Box::into_raw(Box::new(State {
        keys,
        held: [false; keys::SLOTS],
        port: None,
    }));
    let mask: CGEventMask = (1 << CGEventType::KeyDown.0)
        | (1 << CGEventType::KeyUp.0)
        | (1 << CGEventType::FlagsChanged.0);
    // SAFETY: `callback` has the signature of CGEventTapCallBack. `state` is a
    // valid pointer that stays valid until this function frees it below.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::HIDEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            Some(callback),
            state.cast(),
        )
    };
    let source = port
        .as_ref()
        .and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
    let (Some(port), Some(source), Some(run_loop)) = (port, source, CFRunLoop::current()) else {
        // SAFETY: `state` comes from `Box::into_raw` above, and no tap uses it.
        let state = unsafe { Box::from_raw(state) };
        let _ = back.send(state.keys);
        let _ = done.send(false);
        return;
    };
    // SAFETY: The run loop has not run yet, so the callback holds no
    // reference to `state`.
    unsafe { (*state).port = Some(port.clone()) };
    // SAFETY: `kCFRunLoopCommonModes` is a constant of CoreFoundation.
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&port, true);
    let _ = done.send(true);
    CFRunLoop::run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_standard_and_extended_keys() {
        let name = |n| keys::from_name(n);
        assert_eq!(sound_key(0x00), name("KeyA"));
        assert_eq!(sound_key(0x24), name("Enter"));
        assert_eq!(sound_key(0x4C), name("NumpadEnter"));
        assert_eq!(sound_key(0x7E), name("ArrowUp"));
        assert_eq!(sound_key(0x36), name("MetaRight"));
        assert_eq!(sound_key(0x3F), None); // kVK_Function
    }

    #[test]
    fn every_mapped_name_has_a_slot() {
        for code in 0..=0x7F {
            if let Some(name) = key_name(code) {
                assert!(keys::from_name(name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn modifiers_use_device_bits() {
        let shift = CGEventFlags::MaskShift.bits();
        // Left Shift down.
        assert_eq!(
            modifier_down(0x38, shift | NX_DEVICELSHIFTKEYMASK),
            Some(true)
        );
        // Right Shift down while Left Shift is held.
        let both = shift | NX_DEVICELSHIFTKEYMASK | NX_DEVICERSHIFTKEYMASK;
        assert_eq!(modifier_down(0x3C, both), Some(true));
        // Left Shift up while Right Shift is held.
        assert_eq!(
            modifier_down(0x38, shift | NX_DEVICERSHIFTKEYMASK),
            Some(false)
        );
        // Right Command up.
        assert_eq!(modifier_down(0x36, 0), Some(false));
        // Right Control down.
        let control = CGEventFlags::MaskControl.bits() | NX_DEVICERCTLKEYMASK;
        assert_eq!(modifier_down(0x3E, control), Some(true));
        assert_eq!(modifier_down(0x00, both), None);
    }

    #[test]
    fn modifiers_without_device_bits_use_generic_bits() {
        let option = CGEventFlags::MaskAlternate.bits();
        assert_eq!(modifier_down(0x3A, option), Some(true));
        assert_eq!(modifier_down(0x3D, 0), Some(false));
    }
}
