use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint, GetDC,
    ReleaseDC, ScreenToClient, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, PAINTSTRUCT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW,
    TTTOOLINFOW as TOOLINFOW, TTS_ALWAYSTIP, TTS_NOPREFIX,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{ExtractIconW, ITaskbarList, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CopyIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DrawIconEx, GetClassLongPtrW, GetCursorPos, GetForegroundWindow,
    GetSystemMetrics, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW, RegisterClassExW,
    SendMessageTimeoutW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowDisplayAffinity,
    SetWindowPos, ShowWindow, TrackPopupMenu, UnregisterClassW, UpdateLayeredWindow,
    WindowFromPoint, DI_NORMAL, GCLP_HICON, GCLP_HICONSM, HICON, HWND_TOPMOST, ICON_BIG,
    ICON_SMALL, IDC_ARROW, IDI_APPLICATION, MA_NOACTIVATE, MF_SEPARATOR, MF_STRING,
    SMTO_ABORTIFHUNG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
    SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, ULW_ALPHA, WINDOWPOS, WINDOW_DISPLAY_AFFINITY, WM_DESTROY, WM_GETICON,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WM_WINDOWPOSCHANGING, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const OVERLAY_CLASS: PCWSTR = w!("GhostFrame_FloatingIslandDock");
const WM_MOUSELEAVE: u32 = 0x02A3;
const DOCK_HEIGHT: i32 = 50;
const BUBBLE_SIZE: i32 = 50;
const ITEM_WIDTH: i32 = 48;
const ICON_DRAW_SIZE: i32 = 28;
const GRIP_WIDTH: i32 = 44;
const WDA_NONE_VAL: u32 = 0;
const WDA_EXCLUDE_VAL: u32 = 0x0000_0011;

struct CloakedItem {
    hwnd: u64,
    window_title: String,
    h_icon: isize,
    slot_rect: RECT,
}

struct OverlayState {
    initialized: bool,
    enabled: bool,
    full_taskbar_cloaked: bool,
    is_collapsed: bool,
    overlay_hwnd: isize,
    tooltip_hwnd: isize,
    taskbar_list: Option<ITaskbarList>,
    pos_x: i32,
    pos_y: i32,
    is_dragging: bool,
    drag_start_mouse: POINT,
    drag_start_win: POINT,
    grip_rect: RECT,
    items: HashMap<u64, CloakedItem>,
    item_order: Vec<u64>,
    hovered_index: i32,
    hovering_grip: bool,
    tracking_mouse: bool,
}

// Raw win32 handles are used strictly on the UI/main thread inside the global mutex
unsafe impl Send for OverlayState {}

impl OverlayState {
    fn new() -> Self {
        Self {
            initialized: false,
            enabled: false,
            full_taskbar_cloaked: false,
            is_collapsed: false,
            overlay_hwnd: 0,
            tooltip_hwnd: 0,
            taskbar_list: None,
            pos_x: -1,
            pos_y: -1,
            is_dragging: false,
            drag_start_mouse: POINT::default(),
            drag_start_win: POINT::default(),
            grip_rect: RECT::default(),
            items: HashMap::new(),
            item_order: Vec::new(),
            hovered_index: -1,
            hovering_grip: false,
            tracking_mouse: false,
        }
    }
}

static STATE: OnceLock<Mutex<OverlayState>> = OnceLock::new();

fn state_lock() -> &'static Mutex<OverlayState> {
    STATE.get_or_init(|| Mutex::new(OverlayState::new()))
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct TaskbarOverlayManager;

impl TaskbarOverlayManager {
    pub fn initialize() {
        let mut st = state_lock().lock().unwrap();
        if st.initialized {
            return;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if let Ok(tbl) = CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER) {
                if tbl.HrInit().is_ok() {
                    st.taskbar_list = Some(tbl);
                }
            }

            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: HINSTANCE(h_inst.0),
                lpszClassName: OVERLAY_CLASS,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
        st.initialized = true;
    }

    pub fn shutdown() {
        Self::restore_all();
        let mut st = state_lock().lock().unwrap();
        unsafe {
            if st.overlay_hwnd != 0 {
                let hwnd = HWND(st.overlay_hwnd as *mut _);
                if IsWindow(hwnd).as_bool() {
                    let _ = KillTimer(hwnd, 1001);
                    let _ = DestroyWindow(hwnd);
                }
                st.overlay_hwnd = 0;
                st.tooltip_hwnd = 0;
            }
            st.taskbar_list = None;
            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let _ = UnregisterClassW(OVERLAY_CLASS, HINSTANCE(h_inst.0));
            CoUninitialize();
        }
        st.initialized = false;
    }

    pub fn set_enabled(enable: bool) {
        {
            let mut st = state_lock().lock().unwrap();
            st.enabled = enable;
        }
        if !enable {
            Self::restore_all();
        }
    }

    pub fn is_enabled() -> bool {
        state_lock().lock().unwrap().enabled
    }

    pub fn set_full_taskbar_cloaked(cloak: bool) {
        state_lock().lock().unwrap().full_taskbar_cloaked = cloak;
    }

    pub fn is_full_taskbar_cloaked() -> bool {
        state_lock().lock().unwrap().full_taskbar_cloaked
    }

    pub fn is_collapsed() -> bool {
        state_lock().lock().unwrap().is_collapsed
    }

    pub fn set_collapsed(collapsed: bool) {
        let mut st = state_lock().lock().unwrap();
        st.is_collapsed = collapsed;
        reposition_dock_locked(&mut st);
    }

    pub fn toggle_collapsed() {
        let mut st = state_lock().lock().unwrap();
        st.is_collapsed = !st.is_collapsed;
        reposition_dock_locked(&mut st);
    }

    pub fn reset_dock_position() {
        let mut st = state_lock().lock().unwrap();
        st.pos_x = -1;
        st.pos_y = -1;
        reposition_dock_locked(&mut st);
    }

    pub fn cloak_window_taskbar_icon(target_hwnd: u64) -> bool {
        let hwnd = HWND(target_hwnd as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(hwnd).as_bool() } {
            return false;
        }
        let mut st = state_lock().lock().unwrap();
        if !st.enabled {
            return false;
        }

        if let Some(tbl) = &st.taskbar_list {
            unsafe {
                let _ = tbl.DeleteTab(hwnd);
            }
        }

        let mut title_buf = [0u16; 256];
        let tlen = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
        let window_title = if tlen > 0 {
            String::from_utf16_lossy(&title_buf[..tlen as usize])
        } else {
            "Cloaked Window".to_string()
        };

        let h_icon = unsafe { extract_window_icon(hwnd) };
        if let Some(old) = st.items.get(&target_hwnd) {
            if old.h_icon != 0 {
                unsafe {
                    let _ = DestroyIcon(HICON(old.h_icon as *mut _));
                }
            }
        } else {
            st.item_order.push(target_hwnd);
        }

        st.items.insert(
            target_hwnd,
            CloakedItem {
                hwnd: target_hwnd,
                window_title,
                h_icon,
                slot_rect: RECT::default(),
            },
        );

        reposition_dock_locked(&mut st);
        true
    }

    pub fn restore_window_taskbar_icon(target_hwnd: u64) -> bool {
        let hwnd = HWND(target_hwnd as *mut _);
        let mut st = state_lock().lock().unwrap();
        if let Some(tbl) = &st.taskbar_list {
            if !hwnd.0.is_null() && unsafe { IsWindow(hwnd).as_bool() } {
                unsafe {
                    let _ = tbl.AddTab(hwnd);
                }
            }
        }

        if let Some(removed) = st.items.remove(&target_hwnd) {
            if removed.h_icon != 0 {
                unsafe {
                    let _ = DestroyIcon(HICON(removed.h_icon as *mut _));
                }
            }
        }
        st.item_order.retain(|&h| h != target_hwnd);
        reposition_dock_locked(&mut st);
        true
    }

    pub fn restore_all() {
        let mut st = state_lock().lock().unwrap();
        if let Some(tbl) = &st.taskbar_list {
            for &h_val in &st.item_order {
                let hwnd = HWND(h_val as *mut _);
                if unsafe { IsWindow(hwnd).as_bool() } {
                    unsafe {
                        let _ = tbl.AddTab(hwnd);
                    }
                }
            }
        }
        for (_, item) in st.items.drain() {
            if item.h_icon != 0 {
                unsafe {
                    let _ = DestroyIcon(HICON(item.h_icon as *mut _));
                }
            }
        }
        st.item_order.clear();
        if st.overlay_hwnd != 0 {
            let overlay = HWND(st.overlay_hwnd as *mut _);
            if unsafe { IsWindow(overlay).as_bool() } {
                unsafe {
                    let _ = ShowWindow(overlay, SW_HIDE);
                }
            }
        }
    }

    pub fn update() {
        let mut st = state_lock().lock().unwrap();
        let dead: Vec<u64> = st
            .item_order
            .iter()
            .copied()
            .filter(|&h| unsafe { !IsWindow(HWND(h as *mut _)).as_bool() })
            .collect();

        if !dead.is_empty() {
            for d in dead {
                if let Some(removed) = st.items.remove(&d) {
                    if removed.h_icon != 0 {
                        unsafe {
                            let _ = DestroyIcon(HICON(removed.h_icon as *mut _));
                        }
                    }
                }
                st.item_order.retain(|&h| h != d);
            }
            reposition_dock_locked(&mut st);
        }
    }
}

unsafe fn extract_window_icon(hwnd: HWND) -> isize {
    let mut h_icon = HICON::default();
    let mut res: usize = 0;

    if SendMessageTimeoutW(
        hwnd,
        WM_GETICON,
        WPARAM(ICON_BIG as usize),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        100,
        Some(&mut res),
    )
    .0 != 0
        && res != 0
    {
        h_icon = CopyIcon(HICON(res as *mut _)).unwrap_or_default();
    }

    if h_icon.0.is_null()
        && SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(ICON_SMALL as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            Some(&mut res),
        )
        .0 != 0
        && res != 0
    {
        h_icon = CopyIcon(HICON(res as *mut _)).unwrap_or_default();
    }

    if h_icon.0.is_null() {
        let cls_icon = GetClassLongPtrW(hwnd, GCLP_HICON);
        if cls_icon != 0 {
            h_icon = CopyIcon(HICON(cls_icon as *mut _)).unwrap_or_default();
        }
    }
    if h_icon.0.is_null() {
        let cls_small = GetClassLongPtrW(hwnd, GCLP_HICONSM);
        if cls_small != 0 {
            h_icon = CopyIcon(HICON(cls_small as *mut _)).unwrap_or_default();
        }
    }

    if h_icon.0.is_null() {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if let Ok(h_proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut path_buf = [0u16; 512];
            let mut sz = path_buf.len() as u32;
            if QueryFullProcessImageNameW(
                h_proc,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(path_buf.as_mut_ptr()),
                &mut sz,
            )
            .is_ok()
            {
                let h_inst = GetModuleHandleW(None).unwrap_or_default();
                h_icon = ExtractIconW(HINSTANCE(h_inst.0), PCWSTR(path_buf.as_ptr()), 0);
            }
            let _ = CloseHandle(h_proc);
        }
    }

    if h_icon.0.is_null() {
        h_icon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
    }

    h_icon.0 as isize
}

fn ensure_overlay_window(st: &mut OverlayState) -> bool {
    if st.overlay_hwnd != 0 && unsafe { IsWindow(HWND(st.overlay_hwnd as *mut _)).as_bool() } {
        return true;
    }
    unsafe {
        let h_inst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            OVERLAY_CLASS,
            w!("GhostFrame Floating Island Dock"),
            WS_POPUP,
            0,
            0,
            100,
            DOCK_HEIGHT,
            None,
            None,
            HINSTANCE(h_inst.0),
            None,
        )
        .unwrap_or_default();

        if hwnd.0.is_null() {
            return false;
        }
        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_EXCLUDE_VAL));
        let _ = SetTimer(hwnd, 1001, 150, None);

        let tip_hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            None,
            WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            hwnd,
            None,
            HINSTANCE(h_inst.0),
            None,
        )
        .unwrap_or_default();

        if !tip_hwnd.0.is_null() {
            let mut tip_text = to_wide("GhostFrame Cloaked App");
            let mut ti = TOOLINFOW {
                cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
                uFlags: TTF_SUBCLASS | TTF_IDISHWND,
                hwnd,
                uId: hwnd.0 as usize,
                lpszText: windows::core::PWSTR(tip_text.as_mut_ptr()),
                ..Default::default()
            };
            SendMessageW(
                tip_hwnd,
                TTM_ADDTOOLW,
                WPARAM(0),
                LPARAM(&mut ti as *mut _ as isize),
            );
        }

        st.overlay_hwnd = hwnd.0 as isize;
        st.tooltip_hwnd = tip_hwnd.0 as isize;
        true
    }
}

fn reposition_dock_locked(st: &mut OverlayState) {
    if st.item_order.is_empty() || !st.enabled {
        if st.overlay_hwnd != 0 {
            let hwnd = HWND(st.overlay_hwnd as *mut _);
            if unsafe { IsWindow(hwnd).as_bool() } {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
        return;
    }

    if !ensure_overlay_window(st) {
        return;
    }

    let hwnd = HWND(st.overlay_hwnd as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    render_layered_overlay_locked(st);
}

// Premultiplied BGRA pixel helper
#[inline]
fn blend_pixel(buf: &mut [u8], w: i32, h: i32, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if x < 0 || y < 0 || x >= w || y >= h || a == 0 {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    let af = a as f32 / 255.0;
    let inv = 1.0 - af;
    let sr = r as f32 * af;
    let sg = g as f32 * af;
    let sb = b as f32 * af;

    buf[idx] = (sb + buf[idx] as f32 * inv).min(255.0) as u8;
    buf[idx + 1] = (sg + buf[idx + 1] as f32 * inv).min(255.0) as u8;
    buf[idx + 2] = (sr + buf[idx + 2] as f32 * inv).min(255.0) as u8;
    buf[idx + 3] = (a as f32 + buf[idx + 3] as f32 * inv).min(255.0) as u8;
}

fn fill_rounded_rect(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    rad: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let x0 = (rx.floor() as i32 - 1).max(0);
    let y0 = (ry.floor() as i32 - 1).max(0);
    let x1 = ((rx + rw).ceil() as i32 + 1).min(bw - 1);
    let y1 = ((ry + rh).ceil() as i32 + 1).min(bh - 1);

    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    let hx = rw * 0.5 - rad;
    let hy = rh * 0.5 - rad;

    for y in y0..=y1 {
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = (px - cx).abs() - hx;
            let dy = (py - cy).abs() - hy;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
            if dist < 0.5 {
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                let alpha = (a as f32 * cov).round() as u8;
                blend_pixel(buf, bw, bh, x, y, r, g, b, alpha);
            }
        }
    }
}

fn stroke_rounded_rect(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    rad: f32,
    thickness: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let x0 = (rx.floor() as i32 - 2).max(0);
    let y0 = (ry.floor() as i32 - 2).max(0);
    let x1 = ((rx + rw).ceil() as i32 + 2).min(bw - 1);
    let y1 = ((ry + rh).ceil() as i32 + 2).min(bh - 1);

    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    let hx = rw * 0.5 - rad;
    let hy = rh * 0.5 - rad;

    for y in y0..=y1 {
        for x in x0..=x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = (px - cx).abs() - hx;
            let dy = (py - cy).abs() - hy;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
            let edge_dist = dist.abs() - thickness * 0.5;
            if edge_dist < 0.5 {
                let cov = (0.5 - edge_dist).clamp(0.0, 1.0);
                let alpha = (a as f32 * cov).round() as u8;
                blend_pixel(buf, bw, bh, x, y, r, g, b, alpha);
            }
        }
    }
}

fn draw_circle(
    buf: &mut [u8],
    bw: i32,
    bh: i32,
    cx: f32,
    cy: f32,
    rad: f32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    let x0 = ((cx - rad).floor() as i32 - 1).max(0);
    let y0 = ((cy - rad).floor() as i32 - 1).max(0);
    let x1 = ((cx + rad).ceil() as i32 + 1).min(bw - 1);
    let y1 = ((cy + rad).ceil() as i32 + 1).min(bh - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy)) - rad;
            if d < 0.5 {
                let cov = (0.5 - d).clamp(0.0, 1.0);
                blend_pixel(buf, bw, bh, x, y, r, g, b, (a as f32 * cov) as u8);
            }
        }
    }
}

fn draw_ghost_emblem(buf: &mut [u8], bw: i32, bh: i32, cx: f32, cy: f32, size: f32, hovered: bool) {
    let r = size * 0.42;
    let (gr, gg, gb) = if hovered {
        (70, 240, 120)
    } else {
        (48, 209, 88)
    };
    draw_circle(buf, bw, bh, cx, cy - r * 0.12, r, gr, gg, gb, 235);
    fill_rounded_rect(
        buf,
        bw,
        bh,
        cx - r,
        cy - r * 0.12,
        r * 2.0,
        r * 1.15,
        r * 0.35,
        gr,
        gg,
        gb,
        235,
    );
    // Eyes
    draw_circle(buf, bw, bh, cx - r * 0.35, cy - r * 0.1, r * 0.2, 16, 20, 26, 255);
    draw_circle(buf, bw, bh, cx + r * 0.35, cy - r * 0.1, r * 0.2, 16, 20, 26, 255);
}

unsafe fn blit_hicon_to_buffer(buf: &mut [u8], bw: i32, bh: i32, h_icon: isize, dx: i32, dy: i32, sz: i32) {
    if h_icon == 0 {
        return;
    }
    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(screen_dc);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: sz,
            biHeight: -sz,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let h_bmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
    if !h_bmp.is_invalid() && !bits.is_null() {
        let old = SelectObject(mem_dc, h_bmp);
        std::ptr::write_bytes(bits as *mut u8, 0, (sz * sz * 4) as usize);
        let _ = DrawIconEx(
            mem_dc,
            0,
            0,
            HICON(h_icon as *mut _),
            sz,
            sz,
            0,
            None,
            DI_NORMAL,
        );
        let src = std::slice::from_raw_parts(bits as *const u8, (sz * sz * 4) as usize);
        for iy in 0..sz {
            for ix in 0..sz {
                let s_idx = ((iy * sz + ix) * 4) as usize;
                let b = src[s_idx];
                let g = src[s_idx + 1];
                let r = src[s_idx + 2];
                let a = src[s_idx + 3];
                if a > 0 {
                    blend_pixel(buf, bw, bh, dx + ix, dy + iy, r, g, b, a);
                } else if r != 0 || g != 0 || b != 0 {
                    blend_pixel(buf, bw, bh, dx + ix, dy + iy, r, g, b, 255);
                }
            }
        }
        SelectObject(mem_dc, old);
        let _ = DeleteObject(h_bmp);
    }
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
}

fn render_layered_overlay_locked(st: &mut OverlayState) {
    if st.overlay_hwnd == 0 {
        return;
    }
    let hwnd = HWND(st.overlay_hwnd as *mut _);
    let count = st.item_order.len() as i32;

    let (dock_w, dock_h) = if st.is_collapsed {
        (BUBBLE_SIZE, BUBBLE_SIZE)
    } else {
        (GRIP_WIDTH + 16 + (count * ITEM_WIDTH), DOCK_HEIGHT)
    };

    unsafe {
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);

        if st.pos_x < 0 || st.pos_y < 0 {
            st.pos_x = screen_w - dock_w - 28;
            st.pos_y = 28;
        }
        let final_x = st.pos_x.clamp(0, (screen_w - dock_w).max(0));
        let final_y = st.pos_y.clamp(0, (screen_h - dock_h).max(0));

        if st.is_collapsed {
            st.grip_rect = RECT {
                left: 0,
                top: 0,
                right: dock_w,
                bottom: dock_h,
            };
        } else {
            st.grip_rect = RECT {
                left: 4,
                top: 4,
                right: GRIP_WIDTH,
                bottom: dock_h - 4,
            };
            for (i, &h_val) in st.item_order.iter().enumerate() {
                if let Some(item) = st.items.get_mut(&h_val) {
                    let left = GRIP_WIDTH + 8 + (i as i32 * ITEM_WIDTH);
                    item.slot_rect = RECT {
                        left,
                        top: 4,
                        right: left + ITEM_WIDTH - 4,
                        bottom: dock_h - 4,
                    };
                }
            }
        }

        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: dock_w,
                biHeight: -dock_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let h_bmp: HBITMAP =
            CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();

        if !h_bmp.is_invalid() && !bits.is_null() {
            let old_bmp = SelectObject(mem_dc, h_bmp);
            let total_bytes = (dock_w * dock_h * 4) as usize;
            let buf = std::slice::from_raw_parts_mut(bits as *mut u8, total_bytes);
            buf.fill(0);

            if st.is_collapsed {
                let w = dock_w as f32;
                let h = dock_h as f32;
                if st.hovering_grip {
                    draw_circle(buf, dock_w, dock_h, w * 0.5, h * 0.5, w * 0.46, 48, 209, 88, 55);
                }
                draw_ghost_emblem(buf, dock_w, dock_h, w * 0.5, h * 0.5, 28.0, st.hovering_grip);
                if count > 0 {
                    draw_circle(buf, dock_w, dock_h, w - 9.5, 9.5, 7.5, 255, 59, 48, 255);
                }
            } else {
                let w = dock_w as f32;
                let h = dock_h as f32;
                fill_rounded_rect(buf, dock_w, dock_h, 1.0, 1.0, w - 2.0, h - 2.0, 16.0, 18, 20, 26, 235);
                stroke_rounded_rect(buf, dock_w, dock_h, 1.0, 1.0, w - 2.0, h - 2.0, 16.0, 1.25, 52, 56, 70, 140);

                // Left hub button
                let gl = st.grip_rect.left as f32;
                let gt = st.grip_rect.top as f32;
                let gw = (st.grip_rect.right - st.grip_rect.left) as f32;
                let gh = (st.grip_rect.bottom - st.grip_rect.top) as f32;
                let (bg_r, bg_g, bg_b, bg_a) = if st.hovering_grip {
                    (36, 42, 56, 240)
                } else {
                    (26, 28, 36, 200)
                };
                fill_rounded_rect(buf, dock_w, dock_h, gl, gt, gw, gh, 10.0, bg_r, bg_g, bg_b, bg_a);
                draw_ghost_emblem(
                    buf,
                    dock_w,
                    dock_h,
                    gl + gw * 0.5,
                    gt + gh * 0.5,
                    22.0,
                    st.hovering_grip,
                );

                // App slots
                for (i, &h_val) in st.item_order.iter().enumerate() {
                    if let Some(item) = st.items.get(&h_val) {
                        let sx = item.slot_rect.left;
                        let sy = item.slot_rect.top;
                        let sw = item.slot_rect.right - item.slot_rect.left;
                        let sh = item.slot_rect.bottom - item.slot_rect.top;
                        if i as i32 == st.hovered_index {
                            fill_rounded_rect(
                                buf,
                                dock_w,
                                dock_h,
                                sx as f32,
                                sy as f32,
                                sw as f32,
                                sh as f32,
                                10.0,
                                42,
                                48,
                                64,
                                170,
                            );
                        }
                        if item.h_icon != 0 {
                            let ix = sx + (sw - ICON_DRAW_SIZE) / 2;
                            let iy = sy + 5;
                            blit_hicon_to_buffer(buf, dock_w, dock_h, item.h_icon, ix, iy, ICON_DRAW_SIZE);
                        }
                        // Mint active dot
                        let px = sx as f32 + (sw as f32 - 8.0) * 0.5;
                        let py = sy as f32 + sh as f32 - 6.0;
                        fill_rounded_rect(buf, dock_w, dock_h, px, py, 8.0, 3.0, 1.5, 48, 209, 88, 255);
                    }
                }
            }

            let pt_src = POINT { x: 0, y: 0 };
            let sz_wnd = SIZE {
                cx: dock_w,
                cy: dock_h,
            };
            let pt_dst = POINT {
                x: final_x,
                y: final_y,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                screen_dc,
                Some(&pt_dst),
                Some(&sz_wnd),
                mem_dc,
                Some(&pt_src),
                None,
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(h_bmp);
        }

        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
}

unsafe fn update_tooltip_text(st: &OverlayState, h_wnd: HWND, text: &str) {
    if st.tooltip_hwnd == 0 {
        return;
    }
    let tip_hwnd = HWND(st.tooltip_hwnd as *mut _);
    let mut wide = to_wide(text);
    let mut ti = TOOLINFOW {
        cbSize: std::mem::size_of::<TOOLINFOW>() as u32,
        uFlags: TTF_SUBCLASS | TTF_IDISHWND,
        hwnd: h_wnd,
        uId: h_wnd.0 as usize,
        lpszText: windows::core::PWSTR(wide.as_mut_ptr()),
        ..Default::default()
    };
    SendMessageW(
        tip_hwnd,
        TTM_UPDATETIPTEXTW,
        WPARAM(0),
        LPARAM(&mut ti as *mut _ as isize),
    );
}

unsafe extern "system" fn overlay_wnd_proc(
    h_wnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h_wnd, &mut ps);
            if let Ok(mut st) = state_lock().lock() {
                render_layered_overlay_locked(&mut st);
            }
            EndPaint(h_wnd, &ps);
            LRESULT(0)
        }
        WM_WINDOWPOSCHANGING => {
            let wp = l_param.0 as *mut WINDOWPOS;
            if !wp.is_null() {
                (*wp).hwndInsertAfter = HWND_TOPMOST;
                (*wp).flags &= !SWP_NOZORDER;
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => {
            let _ = SetWindowPos(
                h_wnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            LRESULT(MA_NOACTIVATE as isize)
        }
        WM_TIMER => {
            if w_param.0 == 1001 && IsWindowVisible(h_wnd).as_bool() {
                let _ = SetWindowPos(
                    h_wnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mouse_x = (l_param.0 & 0xFFFF) as i16 as i32;
            let mouse_y = ((l_param.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut st = state_lock().lock().unwrap();

            if st.is_dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let new_x = st.drag_start_win.x + (pt.x - st.drag_start_mouse.x);
                let new_y = st.drag_start_win.y + (pt.y - st.drag_start_mouse.y);
                st.pos_x = new_x;
                st.pos_y = new_y;
                let _ = SetWindowPos(
                    h_wnd,
                    HWND_TOPMOST,
                    new_x,
                    new_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE,
                );
                return LRESULT(0);
            }

            if !st.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h_wnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                st.tracking_mouse = true;
            }

            if st.is_collapsed {
                st.hovering_grip = true;
                let count = st.item_order.len();
                update_tooltip_text(
                    &st,
                    h_wnd,
                    &format!(
                        "GhostFrame: {count} Cloaked App(s)\nClick to Expand Hub | Drag to Move Anywhere"
                    ),
                );
                render_layered_overlay_locked(&mut st);
                return LRESULT(0);
            }

            let over_grip = mouse_x >= st.grip_rect.left
                && mouse_x <= st.grip_rect.right
                && mouse_y >= st.grip_rect.top
                && mouse_y <= st.grip_rect.bottom;

            if over_grip != st.hovering_grip {
                st.hovering_grip = over_grip;
                render_layered_overlay_locked(&mut st);
            }

            if over_grip {
                update_tooltip_text(
                    &st,
                    h_wnd,
                    "GhostFrame Hub\nClick to Collapse into Bubble | Drag to Move Anywhere",
                );
                return LRESULT(0);
            }

            let mut new_hover = -1i32;
            for (i, &h_val) in st.item_order.iter().enumerate() {
                if let Some(item) = st.items.get(&h_val) {
                    let r = item.slot_rect;
                    if mouse_x >= r.left && mouse_x <= r.right && mouse_y >= r.top && mouse_y <= r.bottom {
                        new_hover = i as i32;
                        break;
                    }
                }
            }

            if new_hover != st.hovered_index {
                st.hovered_index = new_hover;
                render_layered_overlay_locked(&mut st);
                if new_hover >= 0 {
                    if let Some(&target) = st.item_order.get(new_hover as usize) {
                        if let Some(item) = st.items.get(&target) {
                            let tip = format!(
                                "{}\nClick to Focus / Minimize | Drag to Move Anywhere",
                                item.window_title
                            );
                            update_tooltip_text(&st, h_wnd, &tip);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let mut st = state_lock().lock().unwrap();
            st.tracking_mouse = false;
            st.hovering_grip = false;
            if st.hovered_index != -1 {
                st.hovered_index = -1;
                render_layered_overlay_locked(&mut st);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetWindowPos(
                h_wnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let mut st = state_lock().lock().unwrap();
            st.is_dragging = true;
            SetCapture(h_wnd);
            let _ = GetCursorPos(&mut st.drag_start_mouse);
            let mut wr = RECT::default();
            let _ = GetWindowRect(h_wnd, &mut wr);
            st.drag_start_win = POINT {
                x: wr.left,
                y: wr.top,
            };
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mouse_x = (l_param.0 & 0xFFFF) as i16 as i32;
            let mouse_y = ((l_param.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut target_to_toggle: Option<HWND> = None;

            {
                let mut st = state_lock().lock().unwrap();
                if st.is_dragging {
                    st.is_dragging = false;
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    let mut cur_pt = POINT::default();
                    let _ = GetCursorPos(&mut cur_pt);
                    let dist = (cur_pt.x - st.drag_start_mouse.x).abs()
                        + (cur_pt.y - st.drag_start_mouse.y).abs();
                    if dist > 4 {
                        st.pos_x = st.drag_start_win.x + (cur_pt.x - st.drag_start_mouse.x);
                        st.pos_y = st.drag_start_win.y + (cur_pt.y - st.drag_start_mouse.y);
                        let _ = SetWindowPos(
                            h_wnd,
                            HWND_TOPMOST,
                            st.pos_x,
                            st.pos_y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                        return LRESULT(0);
                    }
                }

                if st.is_collapsed {
                    st.is_collapsed = false;
                    reposition_dock_locked(&mut st);
                    return LRESULT(0);
                }

                if mouse_x >= st.grip_rect.left
                    && mouse_x <= st.grip_rect.right
                    && mouse_y >= st.grip_rect.top
                    && mouse_y <= st.grip_rect.bottom
                {
                    st.is_collapsed = true;
                    reposition_dock_locked(&mut st);
                    return LRESULT(0);
                }

                for &h_val in &st.item_order {
                    if let Some(item) = st.items.get(&h_val) {
                        let r = item.slot_rect;
                        if mouse_x >= r.left && mouse_x <= r.right && mouse_y >= r.top && mouse_y <= r.bottom {
                            target_to_toggle = Some(HWND(h_val as *mut _));
                            break;
                        }
                    }
                }
            }

            if let Some(target) = target_to_toggle {
                if IsWindow(target).as_bool() {
                    if IsIconic(target).as_bool() {
                        let _ = ShowWindow(target, SW_RESTORE);
                        let _ = SetForegroundWindow(target);
                    } else if GetForegroundWindow() == target {
                        let _ = ShowWindow(target, SW_MINIMIZE);
                    } else {
                        let _ = SetForegroundWindow(target);
                    }
                }
            }
            let _ = WindowFromPoint(POINT::default());
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut client_pt = pt;
            let _ = ScreenToClient(h_wnd, &mut client_pt);

            let (clicked_target, is_collapsed) = {
                let st = state_lock().lock().unwrap();
                let mut found = None;
                for &h_val in &st.item_order {
                    if let Some(item) = st.items.get(&h_val) {
                        let r = item.slot_rect;
                        if client_pt.x >= r.left
                            && client_pt.x <= r.right
                            && client_pt.y >= r.top
                            && client_pt.y <= r.bottom
                        {
                            found = Some(h_val);
                            break;
                        }
                    }
                }
                (found, st.is_collapsed)
            };

            let h_menu = CreatePopupMenu().unwrap_or_default();
            if clicked_target.is_some() {
                let _ = AppendMenuW(h_menu, MF_STRING, 101, w!("Focus / Bring to Front"));
                let _ = AppendMenuW(h_menu, MF_STRING, 102, w!("Minimize Window"));
                let _ = AppendMenuW(h_menu, MF_SEPARATOR, 0, None);
                let _ = AppendMenuW(h_menu, MF_STRING, 103, w!("Restore to Windows Taskbar (Uncloak)"));
                let _ = AppendMenuW(h_menu, MF_SEPARATOR, 0, None);
            }
            let collapse_lbl = if is_collapsed {
                w!("Expand Hub Shelf")
            } else {
                w!("Collapse into Bubble")
            };
            let _ = AppendMenuW(h_menu, MF_STRING, 201, collapse_lbl);
            let _ = AppendMenuW(h_menu, MF_STRING, 202, w!("Reset Dock to Top-Right"));

            let _ = SetForegroundWindow(h_wnd);
            let cmd = TrackPopupMenu(h_menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h_wnd, None).0;
            let _ = DestroyMenu(h_menu);

            if let Some(target_val) = clicked_target {
                let target = HWND(target_val as *mut _);
                if cmd == 101 {
                    let _ = ShowWindow(target, SW_RESTORE);
                    let _ = SetForegroundWindow(target);
                } else if cmd == 102 {
                    let _ = ShowWindow(target, SW_MINIMIZE);
                } else if cmd == 103 {
                    TaskbarOverlayManager::restore_window_taskbar_icon(target_val);
                    let _ = SetWindowDisplayAffinity(target, WINDOW_DISPLAY_AFFINITY(WDA_NONE_VAL));
                }
            }

            if cmd == 201 {
                TaskbarOverlayManager::toggle_collapsed();
            } else if cmd == 202 {
                TaskbarOverlayManager::reset_dock_position();
            }

            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(h_wnd, msg, w_param, l_param),
    }
}
