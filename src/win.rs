//! Windows front end: a tray icon, the window, and a low-level keyboard hook.
//! The hook also sees keys Windows keeps for itself, such as Tab in Alt+Tab.

use crate::audio::{self, Msg, VOLUME};
use crate::{pack, ui};
use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc::Sender, Arc, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "keythock-window";
const WM_TRAY: u32 = WM_APP + 1;
const WM_RELOAD: u32 = WM_APP + 2;
pub const WM_CHOOSE: u32 = WM_APP + 3;
const WM_SHOW: u32 = WM_APP + 4;
const ID_WINDOW: usize = 5;

static KEYS: OnceLock<Sender<Msg>> = OnceLock::new();
static MUTED: AtomicBool = AtomicBool::new(false);
const ID_OPEN: usize = 1;
const ID_MUTE: usize = 2;
const ID_STARTUP: usize = 3;
const ID_QUIT: usize = 4;
const ID_VOLUME: usize = 1000; // + percent
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

struct App {
    tx: Sender<Msg>,
    pack_path: Option<PathBuf>,
    pack_name: String,
    taskbar_created: u32,
}

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn settings_file() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    base.join("keythock").join("settings.txt")
}

fn read_settings() -> (Option<PathBuf>, u32) {
    let text = std::fs::read_to_string(settings_file()).unwrap_or_default();
    let mut lines = text.lines();
    let path = lines.next().filter(|l| !l.is_empty()).map(PathBuf::from);
    let volume = lines.next().and_then(|l| l.parse().ok()).unwrap_or(70);
    (path, volume)
}

fn write_settings(path: Option<&Path>) {
    let file = settings_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let path = path.and_then(Path::to_str).unwrap_or("");
    let _ = std::fs::write(file, format!("{path}\n{}\n", VOLUME.load(Ordering::Relaxed)));
}

unsafe fn message(text: &str) {
    MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Clickity").as_ptr(), MB_OK | MB_ICONWARNING);
}

// Dialogs run a nested message loop that re-enters window_proc, so these take a
// raw pointer and never hold a reference to App across a dialog.
unsafe fn load(app: *mut App, path: PathBuf) -> bool {
    match pack::load(&path) {
        Ok(p) => {
            (*app).pack_name = p.name.clone();
            let _ = (*app).tx.send(Msg::Load(Arc::new(p)));
            write_settings(Some(&path));
            (*app).pack_path = Some(path);
            ui::set_pack(&(*app).pack_name);
            true
        }
        Err(e) => {
            message(&format!("Could not load {}\n\n{e}", path.display()));
            false
        }
    }
}

unsafe fn choose_zip(owner: HWND) -> Option<PathBuf> {
    let mut file = [0u16; 2048];
    let filter: Vec<u16> = "Sound pack (*.zip)\0*.zip\0\0".encode_utf16().collect();
    let mut dialog: OPENFILENAMEW = std::mem::zeroed();
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = file.as_mut_ptr();
    dialog.nMaxFile = file.len() as u32;
    dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    SetForegroundWindow(owner);
    if GetOpenFileNameW(&mut dialog) == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0)?;
    Some(OsString::from_wide(&file[..len]).into())
}

unsafe fn starts_with_windows() -> bool {
    RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide("keythock").as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS
}

unsafe fn set_start_with_windows(on: bool) {
    let (key, name) = (wide(RUN_KEY), wide("keythock"));
    if on {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut command = OsString::from("\"");
        command.push(exe);
        command.push("\"");
        let value = wide(command);
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
    }
}

unsafe fn tray(window: HWND, app: &App, action: u32) {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = app_icon();
    let name = if app.pack_name.is_empty() { "no sound pack" } else { &app.pack_name };
    let tip = format!("Clickity - {name}{}", if MUTED.load(Ordering::Relaxed) { " (muted)" } else { "" });
    for (d, s) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *d = s;
    }
    Shell_NotifyIconW(action, &data);
}

pub unsafe fn app_icon() -> HICON {
    LoadIconW(GetModuleHandleW(null()), 1usize as *const u16)
}

unsafe fn menu(window: HWND, app: *mut App) {
    let popup = CreatePopupMenu();
    let item = |m: HMENU, id: usize, text: &str, checked: bool| {
        AppendMenuW(m, MF_STRING | if checked { MF_CHECKED } else { 0 }, id, wide(text).as_ptr());
    };
    item(popup, ID_WINDOW, "Open Clickity", false);
    item(popup, ID_OPEN, "Open sound pack (.zip)...", false);
    item(popup, ID_MUTE, "Mute", MUTED.load(Ordering::Relaxed));
    let volumes = CreatePopupMenu();
    let current = VOLUME.load(Ordering::Relaxed);
    for v in [10, 25, 40, 55, 70, 85, 100, 150, 200] {
        item(volumes, ID_VOLUME + v, &format!("{v}%"), current == v as u32);
    }
    AppendMenuW(popup, MF_POPUP, volumes as usize, wide("Volume").as_ptr());
    item(popup, ID_STARTUP, "Start with Windows", starts_with_windows());
    AppendMenuW(popup, MF_SEPARATOR, 0, null());
    item(popup, ID_QUIT, "Quit", false);
    let mut point = POINT { x: 0, y: 0 };
    GetCursorPos(&mut point);
    SetForegroundWindow(window);
    let chosen = TrackPopupMenu(popup, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, 0, window, null()) as usize;
    DestroyMenu(popup);
    match chosen {
        ID_OPEN => {
            if let Some(path) = choose_zip(window) {
                load(app, path);
            }
        }
        ID_MUTE => {
            MUTED.fetch_xor(true, Ordering::Relaxed);
        }
        ID_WINDOW => ui::show(window),
        ID_STARTUP => set_start_with_windows(!starts_with_windows()),
        ID_QUIT => {
            DestroyWindow(window);
            return;
        }
        v if v >= ID_VOLUME => {
            VOLUME.store((v - ID_VOLUME) as u32, Ordering::Relaxed);
            let path = (*app).pack_path.clone();
            write_settings(path.as_deref());
        }
        _ => return,
    }
    tray(window, &*app, NIM_MODIFY);
}

/// Longer than any auto-repeat delay: a key "held" without a repeat for this
/// long lost its release (for example behind Win+L).
const STALE_MS: u32 = 1200;

/// When each held key last reported "down"; used only on the hook thread.
static mut HELD: [Option<u32>; 256] = [None; 256];

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        key_event(&*(lparam as *const KBDLLHOOKSTRUCT));
    }
    CallNextHookEx(null_mut(), code, wparam, lparam)
}

unsafe fn key_event(k: &KBDLLHOOKSTRUCT) {
    // Scan codes above 0xFF are the fake Shift/Ctrl sent around some keys.
    if k.scanCode == 0 || k.scanCode > 0xff {
        return;
    }
    let mut code = (k.scanCode & 0x7f) as u8;
    let mut extended = k.flags & LLKHF_EXTENDED != 0;
    match k.vkCode {
        0x13 => (code, extended) = (0x45, true),  // Pause
        0x90 => (code, extended) = (0x45, false), // Num Lock
        0xA1 => extended = false,                 // right Shift
        _ if extended && (code == 0x2a || code == 0x36) => return,
        _ => {}
    }
    let key = code | if extended { 128 } else { 0 };
    let pressed = k.flags & LLKHF_UP == 0;
    let held = &mut (*std::ptr::addr_of_mut!(HELD))[key as usize];
    let repeat = pressed && held.is_some_and(|t| k.time.wrapping_sub(t) < STALE_MS);
    *held = pressed.then_some(k.time);
    if !repeat && !MUTED.load(Ordering::Relaxed) {
        if let Some(tx) = KEYS.get() {
            let _ = tx.send(Msg::Key { key, pressed });
        }
    }
}

/// The hook gets its own thread so that loading a pack never delays typing.
fn start_keyboard_hook() {
    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), GetModuleHandleW(null()), 0);
        if hook.is_null() {
            return message("Could not listen to the keyboard.");
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
    });
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let app = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut App;
    if app.is_null() {
        return DefWindowProcW(window, msg, wparam, lparam);
    }
    match msg {
        WM_CHOOSE => {
            if let Some(path) = choose_zip(window) {
                load(app, path);
                tray(window, &*app, NIM_MODIFY);
            }
            return 0;
        }
        WM_SHOW => {
            ui::show(window);
            return 0;
        }
        WM_TRAY => {
            if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
                menu(window, app);
            }
            return 0;
        }
        WM_RELOAD => {
            if let (Some(path), _) = read_settings() {
                load(app, path);
                tray(window, &*app, NIM_MODIFY);
            }
            return 0;
        }
        WM_DESTROY => {
            tray(window, &*app, NIM_DELETE);
            PostQuitMessage(0);
            return 0;
        }
        // Explorer restarted: put the icon back.
        m if m == (*app).taskbar_created => tray(window, &*app, NIM_ADD),
        _ => {}
    }
    DefWindowProcW(window, msg, wparam, lparam)
}

pub fn run() {
    // A zip passed on the command line (or dropped onto the .exe).
    let argument = std::env::args_os().nth(1).map(PathBuf::from).map(|p| std::path::absolute(&p).unwrap_or(p));
    unsafe {
        SetProcessDPIAware();
        let class = wide(CLASS);
        CreateMutexW(null(), 0, wide("Local\\keythock-single-instance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(class.as_ptr(), null());
            match argument {
                Some(path) if !other.is_null() => {
                    VOLUME.store(read_settings().1, Ordering::Relaxed);
                    write_settings(Some(&path));
                    PostMessageW(other, WM_RELOAD, 0, 0);
                }
                _ => {
                    PostMessageW(other, WM_SHOW, 0, 0);
                }
            }
            return;
        }

        let instance = GetModuleHandleW(null());
        if app_icon().is_null() {
            return message("Could not load the Clickity application icon.");
        }
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = instance;
        wc.hIcon = app_icon();
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        // A normal window that is never shown.
        let window = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
        if window.is_null() {
            return message("Could not create the window.");
        }

        let (saved, volume) = read_settings();
        VOLUME.store(volume.min(200), Ordering::Relaxed);
        let tx = audio::start();
        let _ = KEYS.set(tx.clone());
        let app = Box::into_raw(Box::new(App {
            tx,
            pack_path: saved.clone(),
            pack_name: String::new(),
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
        }));
        SetWindowLongPtrW(window, GWLP_USERDATA, app as isize);
        tray(window, &*app, NIM_ADD);

        ui::show(window);
        if let Some(path) = argument.or(saved) {
            load(app, path);
        }
        tray(window, &*app, NIM_MODIFY);
        start_keyboard_hook();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
