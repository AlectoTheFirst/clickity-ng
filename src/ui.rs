//! The clickity window: a 9:16 graphite panel drawn with plain GDI.
//! It only exists while open, and repaints only when Windows asks.

use std::os::windows::process::CommandExt;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::{wide, WM_CHOOSE};

const CLASS: &str = "clickity-ui";
const W: i32 = 360; // 9:16, in 96-DPI units
const H: i32 = 640;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
const GRAPHITE: u32 = rgb(36, 37, 41);
const CARD: u32 = rgb(49, 51, 56);
const LINE: u32 = rgb(70, 72, 79);
const WHITE: u32 = rgb(255, 255, 255);
const MUTED: u32 = rgb(176, 178, 186);
const PINK: u32 = rgb(244, 194, 194);

const FALLBACK: &str = "https://poducts-daksh.vercel.app";
const STIKI: &str = "https://stiki.dakshsharma.tech";
const STIKI_ICON: &str = "https://stiki.dakshsharma.tech/shape.ico";
const PRODUCTS: [(&str, &str, &str); 3] = [
	("Philosopher OKF", "OKF Skill to Stufy from.", "https://products.dakshsharma.tech/#project=philosopher-okf"),
    ("Drawboard", "Real-time collaborative whiteboard", "https://products.dakshsharma.tech/#project=drawboard"),
    ("API Testing Tool TUI", "Terminal-first API client", "https://products.dakshsharma.tech/#project=volt-ui"),
];

// Clickable areas: left, top, right, bottom.
const CHOOSE: [i32; 4] = [40, 250, 320, 320];
const MAKER: [i32; 4] = [24, 560, 336, 616];
const fn row(i: i32) -> [i32; 4] {
    [24, 396 + i * 52, 336, 442 + i * 52]
}

static mut WINDOW: HWND = null_mut();
static mut OWNER: HWND = null_mut();
static mut ICON: HICON = null_mut();
static mut PACK: String = String::new();
static mut DPI: i32 = 96;

unsafe fn s(v: i32) -> i32 {
    v * DPI / 96
}

unsafe fn rect(a: [i32; 4]) -> RECT {
    RECT { left: s(a[0]), top: s(a[1]), right: s(a[2]), bottom: s(a[3]) }
}

fn no_window(program: &str) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Opens `url`, or the fallback page if it does not answer.
fn open_link(url: &'static str) {
    std::thread::spawn(move || {
        let ok = no_window("curl.exe")
            .args(["-sfL", "--max-time", "4", "-o", "NUL", url])
            .status()
            .map_or(true, |s| s.success()); // without curl, just try the link
        let target = if ok { url } else { FALLBACK };
        unsafe {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
    });
}

fn icon_file() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_default();
    base.join("keythock").join("stiki.ico")
}

/// Downloads the STIKI icon once; it appears the next time the window paints.
fn fetch_icon() {
    let file = icon_file();
    if file.exists() {
        return;
    }
    std::thread::spawn(move || {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let ok = no_window("curl.exe")
            .args(["-sfL", "--max-time", "10", "-o"])
            .arg(&file)
            .arg(STIKI_ICON)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            let _ = std::fs::remove_file(&file);
        } else {
            unsafe {
                if !WINDOW.is_null() {
                    InvalidateRect(WINDOW, null(), 0);
                }
            }
        }
    });
}

unsafe fn panel(dc: HDC, area: [i32; 4], fill: u32, border: u32) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, s(1).max(1), border);
    let (old_brush, old_pen) = (SelectObject(dc, brush), SelectObject(dc, pen));
    let r = rect(area);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, s(18), s(18));
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
    DeleteObject(pen);
}

unsafe fn text(dc: HDC, value: &str, area: [i32; 4], size: i32, bold: bool, color: u32, align: u32) {
    let face = wide("Segoe UI");
    let font = CreateFontW(-s(size), 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    let old = SelectObject(dc, font);
    SetTextColor(dc, color);
    let mut r = rect(area);
    let value = wide(value);
    DrawTextW(dc, value.as_ptr(), -1, &mut r, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn paint(window: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(window, &mut ps);
    let mut all: RECT = std::mem::zeroed();
    GetClientRect(window, &mut all);
    let background = CreateSolidBrush(GRAPHITE);
    FillRect(dc, &all, background);
    DeleteObject(background);
    SetBkMode(dc, TRANSPARENT as _);

    text(dc, "clickity", [0, 56, W, 108], 36, true, WHITE, DT_CENTER);
    text(dc, "keyboard sounds as you type", [0, 108, W, 132], 13, false, MUTED, DT_CENTER);

    panel(dc, CHOOSE, CARD, PINK);
    text(dc, "Choose the .zip input file", CHOOSE, 17, true, WHITE, DT_CENTER);
    let pack = &*std::ptr::addr_of!(PACK);
    let status = if pack.is_empty() { "No sound pack loaded".to_string() } else { format!("Playing: {pack}") };
    text(dc, &status, [24, 328, 336, 354], 12, false, MUTED, DT_CENTER);

    text(dc, "More products", [24, 368, 336, 392], 12, true, PINK, DT_LEFT);
    for (i, (name, about, _)) in PRODUCTS.iter().enumerate() {
        let r = row(i as i32);
        panel(dc, r, CARD, LINE);
        text(dc, name, [r[0] + 14, r[1] + 4, r[2] - 10, r[1] + 25], 13, true, WHITE, DT_LEFT);
        text(dc, about, [r[0] + 14, r[1] + 23, r[2] - 10, r[3] - 3], 11, false, MUTED, DT_LEFT);
    }

    panel(dc, MAKER, GRAPHITE, LINE);
    text(dc, "from the maker of:", [44, MAKER[1], 180, MAKER[3]], 13, false, MUTED, DT_LEFT);
    if ICON.is_null() {
        let path = wide(icon_file());
        ICON = LoadImageW(null_mut(), path.as_ptr(), IMAGE_ICON, s(28), s(28), LR_LOADFROMFILE) as HICON;
    }
    if !ICON.is_null() {
        DrawIconEx(dc, s(190), s(574), ICON, s(28), s(28), 0, null_mut(), DI_NORMAL);
    }
    text(dc, "STIKI", [228, MAKER[1], 320, MAKER[3]], 17, true, PINK, DT_LEFT);
    EndPaint(window, &ps);
}

unsafe fn hit(lparam: LPARAM) -> Option<usize> {
    let (x, y) = ((lparam & 0xffff) as i16 as i32, ((lparam >> 16) & 0xffff) as i16 as i32);
    let inside = |a: [i32; 4]| {
        let r = rect(a);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    };
    [CHOOSE, MAKER, row(0), row(1), row(2)].into_iter().position(inside)
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(window),
        WM_LBUTTONUP => match hit(lparam) {
            Some(0) => {
                PostMessageW(OWNER, WM_CHOOSE, 0, 0);
            }
            Some(1) => open_link(STIKI),
            Some(n) => open_link(PRODUCTS[n - 2].2),
            None => {}
        },
        WM_SETCURSOR if (lparam & 0xffff) as u32 == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(window, &mut p);
            let packed = (p.x as u16 as isize) | ((p.y as u16 as isize) << 16);
            SetCursor(LoadCursorW(null_mut(), if hit(packed).is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        // Closing only closes the window; sounds keep playing from the tray.
        WM_DESTROY => WINDOW = null_mut(),
        _ => return DefWindowProcW(window, msg, wparam, lparam),
    }
    0
}

pub unsafe fn set_pack(name: &str) {
    PACK = name.to_string();
    if !WINDOW.is_null() {
        InvalidateRect(WINDOW, null(), 0);
    }
}

pub unsafe fn show(owner: HWND) {
    OWNER = owner;
    if !WINDOW.is_null() {
        ShowWindow(WINDOW, SW_RESTORE);
        SetForegroundWindow(WINDOW);
        return;
    }
    let screen = GetDC(null_mut());
    DPI = GetDeviceCaps(screen, LOGPIXELSY as _);
    ReleaseDC(null_mut(), screen);
    // Shrink on small screens, keeping 9:16.
    let room = GetSystemMetrics(SM_CYSCREEN) - 100;
    DPI = DPI.min(room * 96 / H);

    let class = wide(CLASS);
    let instance = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(window_proc);
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    wc.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    RegisterClassW(&wc); // fails harmlessly after the first time

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = RECT { left: 0, top: 0, right: s(W), bottom: s(H) };
    AdjustWindowRect(&mut r, style, 0);
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
    let y = ((GetSystemMetrics(SM_CYSCREEN) - height) / 2 - 20).max(0);
    WINDOW = CreateWindowExW(0, class.as_ptr(), wide("clickity").as_ptr(), style, x, y, width, height, null_mut(), null_mut(), instance, null());
    fetch_icon();
    ShowWindow(WINDOW, SW_SHOW);
    SetForegroundWindow(WINDOW);
}
