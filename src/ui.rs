//! The Clickity window: a minimal dark panel with one soft flame gradient.
//! Drawn with plain GDI. It only exists while open, and repaints only when Windows asks.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::{wide, WM_CHOOSE};

const CLASS: &str = "clickity-ui";
const W: i32 = 360;
const H: i32 = 720;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}
const BACKGROUND: u32 = rgb(0, 0, 0);
const BAR: u32 = rgb(22, 22, 24);
const CHIP: u32 = rgb(52, 52, 57);
const LINE: u32 = rgb(44, 44, 48);
const WHITE: u32 = rgb(255, 255, 255);
const DIM: u32 = rgb(122, 122, 128);

const STIKI: &str = "https://stiki.dakshsharma.tech";
const PRODUCTS: [(&str, &str); 1] = [("STIKI", STIKI)];

// Layout in 96-DPI units: left, top, right, bottom.
const FLAME: [i32; 4] = [16, 72, 344, 560];
const FOOTER: [i32; 4] = [16, 636, 344, 700];
const CHOOSE: [i32; 4] = [16, 636, 284, 700];
const MENU_BUTTON: [i32; 4] = [292, 648, 332, 688];
const CLOSE: [i32; 4] = [308, 14, 344, 50];
const WINDOW_RADIUS: i32 = 28;
const MAKER_OPEN_TOP: i32 = 480;
const MAKER_CLOSED_TOP: i32 = 628;
const MAKER_HEIGHT: i32 = 140;
const MENU_TIMER: usize = 1;
const DRAG_HEIGHT: i32 = 72;
const fn product_row(top: i32) -> [i32; 4] {
    [32, top + 58, 328, top + 110]
}

static mut WINDOW: HWND = null_mut();
static mut OWNER: HWND = null_mut();
static mut PACK: String = String::new();
static mut MENU_OPEN: bool = false;
static mut MENU_PROGRESS: i32 = 0;
static mut DPI: i32 = 96;
static mut FLAME_BITMAP: HBITMAP = null_mut();
static mut STIKI_ICON: HICON = null_mut();
static mut STIKI_ICON_ATTEMPTED: bool = false;

unsafe fn s(v: i32) -> i32 {
    v * DPI / 96
}

unsafe fn rect(a: [i32; 4]) -> RECT {
    RECT { left: s(a[0]), top: s(a[1]), right: s(a[2]), bottom: s(a[3]) }
}

/// Opens a link outside the app.
fn open_link(url: &'static str) {
    std::thread::spawn(move || unsafe {
        ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
    });
}

fn stiki_icon_file() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("keythock").join("stiki.ico")
}

unsafe fn stiki_icon() -> HICON {
    if !STIKI_ICON.is_null() {
        return STIKI_ICON;
    }
    if *std::ptr::addr_of!(STIKI_ICON_ATTEMPTED) {
        return null_mut();
    }
    STIKI_ICON_ATTEMPTED = true;

    let file = stiki_icon_file();
    if !file.exists() {
        if let Some(dir) = file.parent() {
            if let Err(error) = std::fs::create_dir_all(dir) {
                eprintln!("Could not cache the STIKI icon: {error}");
                return null_mut();
            }
        }
        if let Err(error) = std::fs::write(&file, include_bytes!("../assets/stiki.ico")) {
            eprintln!("Could not cache the STIKI icon: {error}");
            return null_mut();
        }
    }

    STIKI_ICON = LoadImageW(null_mut(), wide(&file).as_ptr(), IMAGE_ICON, s(32), s(32), LR_LOADFROMFILE) as HICON;
    if STIKI_ICON.is_null() {
        eprintln!("Could not load the STIKI icon from {}", file.display());
    }
    STIKI_ICON
}

unsafe fn maker_top() -> i32 {
    let progress = *std::ptr::addr_of!(MENU_PROGRESS);
    MAKER_CLOSED_TOP - (MAKER_CLOSED_TOP - MAKER_OPEN_TOP) * progress / 100
}

unsafe fn animate_menu(window: HWND, open: bool) {
    MENU_OPEN = open;
    let target = if open { 100 } else { 0 };
    if *std::ptr::addr_of!(MENU_PROGRESS) == target {
        return;
    }
    if SetTimer(window, MENU_TIMER, 15, None) == 0 {
        eprintln!("Could not start the maker menu animation");
        MENU_PROGRESS = target;
        InvalidateRect(window, null(), 0);
    }
}

unsafe fn panel(dc: HDC, area: [i32; 4], fill: u32, border: u32, radius: i32) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, s(1).max(1), border);
    let (old_brush, old_pen) = (SelectObject(dc, brush), SelectObject(dc, pen));
    let r = rect(area);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, s(radius), s(radius));
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(brush);
    DeleteObject(pen);
}

unsafe fn line(dc: HDC, color: u32, width: i32, from: (i32, i32), to: (i32, i32)) {
    let pen = CreatePen(PS_SOLID, s(width).max(1), color);
    let old = SelectObject(dc, pen);
    MoveToEx(dc, s(from.0), s(from.1), null_mut());
    LineTo(dc, s(to.0), s(to.1));
    SelectObject(dc, old);
    DeleteObject(pen);
}

unsafe fn text(dc: HDC, value: &str, area: [i32; 4], size: i32, bold: bool, color: u32, align: u32) {
    let face = wide("Segoe UI");
    let font = CreateFontW(-s(size), 0, 0, 0, if bold { 600 } else { 400 }, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    let old = SelectObject(dc, font);
    SetTextColor(dc, color);
    let mut r = rect(area);
    let value = wide(value);
    DrawTextW(dc, value.as_ptr(), -1, &mut r, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(font);
}

/// Black -> deep red -> orange -> amber -> pale cream.
fn heat(t: f32) -> (f32, f32, f32) {
    const STOPS: [(f32, f32, f32, f32); 6] = [
        (0.00, 0.0, 0.0, 0.0),
        (0.22, 96.0, 6.0, 8.0),
        (0.45, 214.0, 24.0, 4.0),
        (0.68, 255.0, 92.0, 0.0),
        (0.86, 255.0, 176.0, 32.0),
        (1.00, 250.0, 222.0, 170.0),
    ];
    for pair in STOPS.windows(2) {
        let (a, ar, ag, ab) = pair[0];
        let (b, br, bg, bb) = pair[1];
        if t <= b {
            let p = ((t - a) / (b - a)).clamp(0.0, 1.0);
            return (ar + (br - ar) * p, ag + (bg - ag) * p, ab + (bb - ab) * p);
        }
    }
    (250.0, 222.0, 170.0)
}

/// Renders the soft flame once into a bitmap, with anti-aliased rounded corners.
unsafe fn make_flame(w: i32, h: i32, radius: i32) -> HBITMAP {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h; // top-down
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB as u32;

    let mut bits: *mut c_void = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() || bits.is_null() {
        return bitmap;
    }
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
    let (wf, hf, rf) = (w as f32, h as f32, radius as f32);

    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / wf, y as f32 / hf);
            // Smooth, layered waves bend the gradient so it reads as a flame.
            let wobble = 0.10 * (u * 5.0 + v * 3.0).sin()
                + 0.07 * (u * 11.0 - v * 6.0 + 1.3).sin()
                + 0.04 * (u * 19.0 + v * 9.0).sin();
            let t = (v * 1.1 - 0.08 + wobble * (0.3 + v)).clamp(0.0, 1.0);
            let (r, g, b) = heat(t);

            // Rounded-corner mask (signed distance), blended into the background.
            let (dx, dy) = (x as f32 + 0.5 - wf / 2.0, y as f32 + 0.5 - hf / 2.0);
            let (qx, qy) = (dx.abs() - (wf / 2.0 - rf), dy.abs() - (hf / 2.0 - rf));
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rf;
            let a = (0.5 - d).clamp(0.0, 1.0);

            let (r, g, b) = ((r * a) as u32, (g * a) as u32, (b * a) as u32);
            pixels[(y * w + x) as usize] = r << 16 | g << 8 | b;
        }
    }
    bitmap
}

unsafe fn paint(window: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let target = BeginPaint(window, &mut ps);
    let mut all: RECT = std::mem::zeroed();
    GetClientRect(window, &mut all);

    // Draw off-screen, then copy once, so nothing flickers.
    let dc = CreateCompatibleDC(target);
    let canvas = CreateCompatibleBitmap(target, all.right, all.bottom);
    let old_canvas = SelectObject(dc, canvas);

    let background = CreateSolidBrush(BACKGROUND);
    FillRect(dc, &all, background);
    DeleteObject(background);
    SetBkMode(dc, TRANSPARENT as _);

    panel(dc, [0, 0, W - 1, H - 1], BACKGROUND, LINE, WINDOW_RADIUS * 2);

    // Header.
    text(dc, "Clickity", [24, 26, 280, 56], 15, true, WHITE, DT_LEFT);

    // The flame.
    if !FLAME_BITMAP.is_null() {
        let f = rect(FLAME);
        let src = CreateCompatibleDC(dc);
        let old = SelectObject(src, FLAME_BITMAP);
        BitBlt(dc, f.left, f.top, f.right - f.left, f.bottom - f.top, src, 0, 0, SRCCOPY);
        SelectObject(src, old);
        DeleteDC(src);
    }

    // Current pack, centered like the selector in the reference.
    let pack = &*std::ptr::addr_of!(PACK);
    if pack.is_empty() {
        text(dc, "No sound pack", [24, 580, 336, 620], 20, false, DIM, DT_CENTER);
    } else {
        text(dc, pack.as_str(), [24, 580, 336, 620], 20, false, WHITE, DT_CENTER);
    }

    // Close button, top right like a normal desktop window.
    line(dc, DIM, 2, (320, 26), (332, 38));
    line(dc, DIM, 2, (332, 26), (320, 38));

    // Footer: a rounded dark card with an arrow chip, a label and the menu icon.
    panel(dc, FOOTER, BAR, BAR, 40);
    panel(dc, [28, 648, 68, 688], CHIP, CHIP, 24);
    line(dc, WHITE, 2, (40, 668), (56, 668));
    line(dc, WHITE, 2, (50, 662), (56, 668));
    line(dc, WHITE, 2, (50, 674), (56, 668));
    text(dc, "Choose ZIP", [80, 648, 260, 688], 14, false, WHITE, DT_LEFT);
    for y in [659, 668, 677] {
        line(dc, DIM, 2, (302, y), (322, y));
    }

    // The compact maker sheet rises from the bottom controls.
    let progress = *std::ptr::addr_of!(MENU_PROGRESS);
    if progress > 0 {
        let top = maker_top();
        panel(dc, [16, top, 344, top + MAKER_HEIGHT], BAR, LINE, 24);
        text(dc, "From the maker of:", [36, top + 8, 324, top + 46], 15, true, WHITE, DT_LEFT);
        let r = product_row(top);
        line(dc, LINE, 1, (r[0], r[1]), (r[2], r[1]));
        let icon = stiki_icon();
        if !icon.is_null() {
            DrawIconEx(dc, s(r[0] + 8), s(r[1] + 9), icon, s(32), s(32), 0, null_mut(), DI_NORMAL);
        }
        text(dc, "STIKI", [r[0] + 52, r[1], r[2] - 30, r[3]], 14, false, WHITE, DT_LEFT);
        text(dc, ">", [r[2] - 24, r[1], r[2], r[3]], 14, false, DIM, DT_CENTER);
    }

    BitBlt(target, 0, 0, all.right, all.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old_canvas);
    DeleteObject(canvas);
    DeleteDC(dc);
    EndPaint(window, &ps);
}

unsafe fn hit(lparam: LPARAM) -> Option<usize> {
    let (x, y) = ((lparam & 0xffff) as i16 as i32, ((lparam >> 16) & 0xffff) as i16 as i32);
    let inside = |a: [i32; 4]| {
        let r = rect(a);
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    };
    if inside(CLOSE) {
        Some(0)
    } else if inside(CHOOSE) {
        Some(1)
    } else if inside(MENU_BUTTON) {
        Some(2)
    } else if *std::ptr::addr_of!(MENU_OPEN) && inside(product_row(maker_top())) {
        Some(3)
    } else {
        None
    }
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(window),
        WM_ERASEBKGND => return 1, // we paint everything ourselves
        WM_LBUTTONUP => match hit(lparam) {
            Some(0) => {
                DestroyWindow(window);
            }
            Some(1) => {
                animate_menu(window, false);
                PostMessageW(OWNER, WM_CHOOSE, 0, 0);
            }
            Some(2) => {
                animate_menu(window, !*std::ptr::addr_of!(MENU_OPEN));
            }
            Some(n) if n >= 3 => {
                animate_menu(window, false);
                open_link(PRODUCTS[n - 3].1);
            }
            _ if MENU_OPEN => {
                animate_menu(window, false);
            }
            _ => {}
        },
        WM_TIMER if wparam == MENU_TIMER => {
            let target = if *std::ptr::addr_of!(MENU_OPEN) { 100 } else { 0 };
            let progress = *std::ptr::addr_of!(MENU_PROGRESS);
            let delta = target - progress;
            if delta == 0 {
                KillTimer(window, MENU_TIMER);
            } else {
                let step = (delta.abs() / 3).max(8);
                let next = progress + delta.signum() * step;
                MENU_PROGRESS = if delta > 0 { next.min(target) } else { next.max(target) };
                if MENU_PROGRESS == target {
                    KillTimer(window, MENU_TIMER);
                }
                InvalidateRect(window, null(), 0);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            // Drag the window by its header.
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            if y < s(DRAG_HEIGHT) && hit(lparam).is_none() {
                ReleaseCapture();
                SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
        }
        WM_SETCURSOR if (lparam & 0xffff) as u32 == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(window, &mut p);
            let packed = (p.x as u16 as isize) | ((p.y as u16 as isize) << 16);
            SetCursor(LoadCursorW(null_mut(), if hit(packed).is_some() { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        // Closing only closes the window; sounds keep playing from the tray.
        WM_DESTROY => {
            WINDOW = null_mut();
            MENU_OPEN = false;
            MENU_PROGRESS = 0;
            KillTimer(window, MENU_TIMER);
            if !FLAME_BITMAP.is_null() {
                DeleteObject(FLAME_BITMAP);
                FLAME_BITMAP = null_mut();
            }
            if !STIKI_ICON.is_null() {
                DestroyIcon(STIKI_ICON);
                STIKI_ICON = null_mut();
            }
            STIKI_ICON_ATTEMPTED = false;
        }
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
    // Shrink on small screens, keeping the Pro Max ratio.
    let room = GetSystemMetrics(SM_CYSCREEN) - 100;
    DPI = DPI.min(room * 96 / H);

    // Render the flame once for this window's size.
    let f = rect(FLAME);
    FLAME_BITMAP = make_flame(f.right - f.left, f.bottom - f.top, s(36));

    let class = wide(CLASS);
    let instance = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(window_proc);
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    wc.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    RegisterClassW(&wc); // fails harmlessly after the first time

    let (width, height) = (s(W), s(H));
    let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
    let y = ((GetSystemMetrics(SM_CYSCREEN) - height) / 2 - 20).max(0);
    WINDOW = CreateWindowExW(0, class.as_ptr(), wide("Clickity").as_ptr(), WS_POPUP, x, y, width, height, null_mut(), null_mut(), instance, null());
    let corner = s(WINDOW_RADIUS * 2);
    let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, corner, corner);
    if SetWindowRgn(WINDOW, region, 1) == 0 && !region.is_null() {
        DeleteObject(region);
    }
    ShowWindow(WINDOW, SW_SHOW);
    SetForegroundWindow(WINDOW);
}