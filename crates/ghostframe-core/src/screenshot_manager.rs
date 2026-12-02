use std::env;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, GetDC, GetDIBits,
    GetStockObject, InvalidateRect, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor,
    UpdateWindow, AlphaBlend, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, AC_SRC_OVER,
    CAPTUREBLT, DIB_RGB_COLORS, DT_CENTER, DT_SINGLELINE, DT_VCENTER, HBITMAP, HGDIOBJ,
    NULL_BRUSH, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, SetFocus, UnregisterHotKey, HOT_KEY_MODIFIERS,
    MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_ESCAPE, VK_F10, VK_F9, VK_SNAPSHOT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CopyImage, CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics,
    GetWindowDisplayAffinity, GetWindowRect, GetWindowThreadProcessId, IsWindow, LoadCursorW,
    RegisterClassExW, SetCursor, SetForegroundWindow, SetWindowDisplayAffinity, ShowWindow,
    UnregisterClassW, IDC_CROSS, IMAGE_BITMAP, LR_COPYRETURNORG, MB_OK, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, WINDOW_DISPLAY_AFFINITY,
    WM_CREATE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
};

use crate::affinity_controller::AffinityController;
use crate::window_manager::{WDA_EXCLUDEFROMCAPTURE_FLAG, WDA_NONE_FLAG};

const SNIP_CLASS: PCWSTR = w!("GhostFrame_SnipOverlay");

struct SnipState {
    include_cloaked: bool,
    hotkey_hwnd: isize,
    snip_hwnd: isize,
    base_bmp: isize,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    is_dragging: bool,
    start_pt: POINT,
    end_pt: POINT,
    affinity_ctrl: Option<Arc<AffinityController>>,
}

unsafe impl Send for SnipState {}

static SNIP_STATE: OnceLock<Mutex<SnipState>> = OnceLock::new();

fn snip_lock() -> &'static Mutex<SnipState> {
    SNIP_STATE.get_or_init(|| {
        Mutex::new(SnipState {
            include_cloaked: true,
            hotkey_hwnd: 0,
            snip_hwnd: 0,
            base_bmp: 0,
            vx: 0,
            vy: 0,
            vw: 0,
            vh: 0,
            is_dragging: false,
            start_pt: POINT::default(),
            end_pt: POINT::default(),
            affinity_ctrl: None,
        })
    })
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn screenshot_dir() -> PathBuf {
    let base = env::var("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Pictures").join("GhostFrame"))
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&base);
    base
}

fn generate_filename(prefix: &str) -> PathBuf {
    let st = unsafe { GetLocalTime() };
    let name = format!(
        "{prefix}{:04}{:02}{:02}_{:02}{:02}{:02}.png",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    );
    screenshot_dir().join(name)
}

unsafe fn save_hbitmap_to_png(h_bmp: HBITMAP, width: i32, height: i32, path: &Path) -> bool {
    if h_bmp.0.is_null() || width <= 0 || height <= 0 {
        return false;
    }
    let screen_dc = GetDC(None);
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let rows = GetDIBits(
        screen_dc,
        h_bmp,
        0,
        height as u32,
        Some(pixels.as_mut_ptr() as *mut c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(None, screen_dc);
    if rows == 0 {
        return false;
    }

    // BGRA -> RGBA with opaque alpha
    for chunk in pixels.chunks_exact_mut(4) {
        chunk.swap(0, 2);
        chunk[3] = 255;
    }

    if let Some(img) = image::RgbaImage::from_raw(width as u32, height as u32, pixels) {
        img.save(path).is_ok()
    } else {
        false
    }
}

unsafe fn copy_hbitmap_to_clipboard(owner: HWND, h_bmp: HBITMAP) -> bool {
    if h_bmp.0.is_null() {
        return false;
    }
    if OpenClipboard(owner).is_err() {
        return false;
    }
    let _ = EmptyClipboard();
    let dup = CopyImage(
        HANDLE(h_bmp.0),
        IMAGE_BITMAP,
        0,
        0,
        LR_COPYRETURNORG,
    )
    .unwrap_or(HANDLE(h_bmp.0));
    let _ = SetClipboardData(2 /* CF_BITMAP */, dup);
    let _ = CloseClipboard();
    true
}

unsafe fn create_composite_screen_bitmap(
    affinity_ctrl: &AffinityController,
    include_cloaked: bool,
) -> Option<(HBITMAP, i32, i32, i32, i32)> {
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if vw <= 0 || vh <= 0 {
        return None;
    }

    let screen_dc = GetDC(None);
    let mem_dc = CreateCompatibleDC(screen_dc);
    let bmp = CreateCompatibleBitmap(screen_dc, vw, vh);
    if bmp.0.is_null() {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return None;
    }
    let old = SelectObject(mem_dc, bmp);

    let _ = DwmFlush();
    if include_cloaked {
        affinity_ctrl.lift_all_affinity_temporarily();
    }

    let _ = BitBlt(mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY | CAPTUREBLT);

    if include_cloaked {
        affinity_ctrl.restore_all_affinity_after_capture();
    }

    SelectObject(mem_dc, old);
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
    Some((bmp, vx, vy, vw, vh))
}

pub struct ScreenshotManager;

impl ScreenshotManager {
    pub fn initialize(hotkey_hwnd: u64, affinity_ctrl: Arc<AffinityController>) {
        let mut st = snip_lock().lock().unwrap();
        st.hotkey_hwnd = hotkey_hwnd as isize;
        st.affinity_ctrl = Some(affinity_ctrl);

        unsafe {
            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(snip_overlay_wnd_proc),
                hInstance: HINSTANCE(h_inst.0),
                hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                lpszClassName: SNIP_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let h_wnd = HWND(hotkey_hwnd as *mut _);
            if !h_wnd.0.is_null() {
                let _ = RegisterHotKey(h_wnd, 9100, HOT_KEY_MODIFIERS(0), VK_F9.0 as u32);
                let _ = RegisterHotKey(h_wnd, 9101, MOD_CONTROL | MOD_SHIFT, b'S' as u32);
                let _ = RegisterHotKey(h_wnd, 9102, HOT_KEY_MODIFIERS(0), VK_F10.0 as u32);
                let _ = RegisterHotKey(h_wnd, 9103, HOT_KEY_MODIFIERS(0), VK_SNAPSHOT.0 as u32);
                let _ = RegisterHotKey(h_wnd, 9104, MOD_CONTROL, VK_SNAPSHOT.0 as u32);
                let _ = RegisterHotKey(h_wnd, 9105, MOD_WIN | MOD_SHIFT, b'S' as u32);
            }
        }
    }

    pub fn shutdown() {
        let mut st = snip_lock().lock().unwrap();
        unsafe {
            let h_wnd = HWND(st.hotkey_hwnd as *mut _);
            if !h_wnd.0.is_null() {
                for id in 9100..=9105 {
                    let _ = UnregisterHotKey(h_wnd, id);
                }
                st.hotkey_hwnd = 0;
            }
            if st.snip_hwnd != 0 {
                let snip = HWND(st.snip_hwnd as *mut _);
                if IsWindow(snip).as_bool() {
                    let _ = DestroyWindow(snip);
                }
                st.snip_hwnd = 0;
            }
            if st.base_bmp != 0 {
                let _ = DeleteObject(HBITMAP(st.base_bmp as *mut _));
                st.base_bmp = 0;
            }
            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let _ = UnregisterClassW(SNIP_CLASS, HINSTANCE(h_inst.0));
        }
        st.affinity_ctrl = None;
    }

    pub fn is_include_cloaked() -> bool {
        snip_lock().lock().unwrap().include_cloaked
    }

    pub fn set_include_cloaked(include: bool) {
        snip_lock().lock().unwrap().include_cloaked = include;
    }

    pub fn capture_screen(affinity_ctrl: &AffinityController) -> (bool, String) {
        let include_cloaked = Self::is_include_cloaked();
        let owner = HWND(snip_lock().lock().unwrap().hotkey_hwnd as *mut _);

        let Some((h_bmp, _, _, vw, vh)) =
            (unsafe { create_composite_screen_bitmap(affinity_ctrl, include_cloaked) })
        else {
            return (false, "Failed to capture screen.".to_string());
        };

        unsafe {
            copy_hbitmap_to_clipboard(owner, h_bmp);
        }
        let path = generate_filename("GhostFrame_Screenshot_");
        let saved = unsafe { save_hbitmap_to_png(h_bmp, vw, vh, &path) };
        unsafe {
            let _ = DeleteObject(h_bmp);
            let _ = MessageBeep(MB_OK);
        }

        let msg = if saved {
            if include_cloaked {
                "Screenshot (Cloaked Included, Zero OBS Leak) COPIED to Clipboard & Saved!"
            } else {
                "Screenshot (Stream View) COPIED to Clipboard & Saved!"
            }
        } else {
            "Screenshot COPIED to Clipboard!"
        };
        (true, msg.to_string())
    }

    pub fn capture_window(target_hwnd: u64, affinity_ctrl: &AffinityController) -> (bool, String) {
        let hwnd = HWND(target_hwnd as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(hwnd).as_bool() } {
            return (false, "Invalid target window for screenshot.".to_string());
        }

        let mut rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rc).is_err() } {
            return (false, "Failed to get target window dimensions.".to_string());
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            return (false, "Target window has zero size.".to_string());
        }

        let owner = HWND(snip_lock().lock().unwrap().hotkey_hwnd as *mut _);
        let mut current_aff = 0u32;
        let mut is_cloaked = affinity_ctrl.is_tracked_excluded(target_hwnd);
        if unsafe { GetWindowDisplayAffinity(hwnd, &mut current_aff).is_ok() } && current_aff != WDA_NONE_FLAG {
            is_cloaked = true;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        let is_own = pid == unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };

        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);
            let win_bmp = CreateCompatibleBitmap(screen_dc, w, h);
            let old = SelectObject(mem_dc, win_bmp);

            if is_cloaked && is_own {
                let _ = DwmFlush();
                let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_NONE_FLAG));
                let _ = BitBlt(mem_dc, 0, 0, w, h, screen_dc, rc.left, rc.top, SRCCOPY | CAPTUREBLT);
                let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_EXCLUDEFROMCAPTURE_FLAG));
            } else {
                let _ = BitBlt(mem_dc, 0, 0, w, h, screen_dc, rc.left, rc.top, SRCCOPY | CAPTUREBLT);
            }

            SelectObject(mem_dc, old);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);

            copy_hbitmap_to_clipboard(owner, win_bmp);
            let path = generate_filename("GhostFrame_Window_");
            let saved = save_hbitmap_to_png(win_bmp, w, h, &path);
            let _ = DeleteObject(win_bmp);
            let _ = MessageBeep(MB_OK);

            let msg = if saved {
                "Window screenshot COPIED to Clipboard & Saved to Pictures\\GhostFrame!"
            } else {
                "Window screenshot COPIED to Clipboard!"
            };
            (true, msg.to_string())
        }
    }

    pub fn start_interactive_snip(affinity_ctrl: &AffinityController) -> bool {
        {
            let st = snip_lock().lock().unwrap();
            if st.snip_hwnd != 0 {
                let existing = HWND(st.snip_hwnd as *mut _);
                if unsafe { IsWindow(existing).as_bool() } {
                    unsafe {
                        let _ = SetForegroundWindow(existing);
                    }
                    return true;
                }
            }
        }

        let include_cloaked = Self::is_include_cloaked();
        let Some((base_bmp, vx, vy, vw, vh)) =
            (unsafe { create_composite_screen_bitmap(affinity_ctrl, include_cloaked) })
        else {
            return false;
        };

        unsafe {
            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let snip_wnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SNIP_CLASS,
                w!("GhostFrame Snip"),
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                HINSTANCE(h_inst.0),
                None,
            )
            .unwrap_or_default();

            if snip_wnd.0.is_null() {
                let _ = DeleteObject(base_bmp);
                return false;
            }

            {
                let mut st = snip_lock().lock().unwrap();
                st.snip_hwnd = snip_wnd.0 as isize;
                st.base_bmp = base_bmp.0 as isize;
                st.vx = vx;
                st.vy = vy;
                st.vw = vw;
                st.vh = vh;
                st.is_dragging = false;
            }

            let _ = SetWindowDisplayAffinity(snip_wnd, WINDOW_DISPLAY_AFFINITY(WDA_EXCLUDEFROMCAPTURE_FLAG));
            let _ = ShowWindow(snip_wnd, SW_SHOW);
            let _ = SetForegroundWindow(snip_wnd);
            let _ = SetFocus(snip_wnd);
            let _ = UpdateWindow(snip_wnd);
        }
        true
    }

    pub fn handle_hotkey(wparam: usize, affinity_ctrl: &AffinityController) -> Option<String> {
        match wparam {
            9100 | 9101 | 9103 | 9104 => {
                let (_, msg) = Self::capture_screen(affinity_ctrl);
                Some(msg)
            }
            9102 | 9105 => {
                Self::start_interactive_snip(affinity_ctrl);
                Some("Stream-Safe Snip Tool opened.".to_string())
            }
            _ => None,
        }
    }
}

unsafe extern "system" fn snip_overlay_wnd_proc(
    h_wnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let _ = SetCursor(LoadCursorW(None, IDC_CROSS).unwrap_or_default());
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let _ = SetCursor(LoadCursorW(None, IDC_CROSS).unwrap_or_default());
            LRESULT(1)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let st = snip_lock().lock().unwrap();
            if st.base_bmp == 0 {
                return DefWindowProcW(h_wnd, msg, w_param, l_param);
            }
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(h_wnd, &mut ps);
            let vw = st.vw;
            let vh = st.vh;

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bmp = CreateCompatibleBitmap(hdc, vw, vh);
            let old_mem = SelectObject(mem_dc, mem_bmp);

            let base_dc = CreateCompatibleDC(hdc);
            let old_base = SelectObject(base_dc, HGDIOBJ(st.base_bmp as *mut _));

            let _ = BitBlt(mem_dc, 0, 0, vw, vh, base_dc, 0, 0, SRCCOPY);

            // Translucent dark wash
            let black_dc = CreateCompatibleDC(hdc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 1,
                    biHeight: 1,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let black_bmp =
                CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
            if !bits.is_null() {
                *(bits as *mut u32) = 0;
            }
            let old_black = SelectObject(black_dc, black_bmp);
            let bf = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 115,
                AlphaFormat: 0,
            };
            let _ = AlphaBlend(mem_dc, 0, 0, vw, vh, black_dc, 0, 0, 1, 1, bf);

            if st.is_dragging {
                let x1 = st.start_pt.x.min(st.end_pt.x);
                let y1 = st.start_pt.y.min(st.end_pt.y);
                let x2 = st.start_pt.x.max(st.end_pt.x);
                let y2 = st.start_pt.y.max(st.end_pt.y);
                let sel_w = x2 - x1;
                let sel_h = y2 - y1;

                if sel_w > 0 && sel_h > 0 {
                    let _ = BitBlt(mem_dc, x1, y1, sel_w, sel_h, base_dc, x1, y1, SRCCOPY);
                    let h_pen = CreatePen(PS_SOLID, 2, windows::Win32::Foundation::COLORREF(0x00FFB400));
                    let old_pen = SelectObject(mem_dc, h_pen);
                    let old_brush = SelectObject(mem_dc, GetStockObject(NULL_BRUSH));
                    let _ = windows::Win32::Graphics::Gdi::Rectangle(mem_dc, x1, y1, x2, y2);
                    SelectObject(mem_dc, old_pen);
                    SelectObject(mem_dc, old_brush);
                    let _ = DeleteObject(h_pen);

                    let badge_y = if y2 + 30 <= vh {
                        y2 + 8
                    } else if y1 >= 30 {
                        y1 - 28
                    } else {
                        y1 + 8
                    };
                    let mut badge_rc = RECT {
                        left: x1,
                        top: badge_y,
                        right: x1 + 115,
                        bottom: badge_y + 24,
                    };
                    let b_brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00161212));
                    let b_pen = CreatePen(PS_SOLID, 1, windows::Win32::Foundation::COLORREF(0x004B3C3C));
                    let ob = SelectObject(mem_dc, b_brush);
                    let op = SelectObject(mem_dc, b_pen);
                    let _ = RoundRect(mem_dc, badge_rc.left, badge_rc.top, badge_rc.right, badge_rc.bottom, 8, 8);
                    SelectObject(mem_dc, ob);
                    SelectObject(mem_dc, op);
                    let _ = DeleteObject(b_brush);
                    let _ = DeleteObject(b_pen);

                    SetBkMode(mem_dc, TRANSPARENT);
                    SetTextColor(mem_dc, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
                    let mut badge_w = to_wide(&format!(" {sel_w} x {sel_h} px "));
                    DrawTextW(mem_dc, &mut badge_w, &mut badge_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
            } else {
                let hint_w = 300;
                let hint_h = 34;
                let hint_x = (vw - hint_w) / 2;
                let mut pill_rc = RECT {
                    left: hint_x,
                    top: 24,
                    right: hint_x + hint_w,
                    bottom: 24 + hint_h,
                };
                let p_brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x001A1616));
                let p_pen = CreatePen(PS_SOLID, 1, windows::Win32::Foundation::COLORREF(0x00413737));
                let ob = SelectObject(mem_dc, p_brush);
                let op = SelectObject(mem_dc, p_pen);
                let _ = RoundRect(mem_dc, pill_rc.left, pill_rc.top, pill_rc.right, pill_rc.bottom, 12, 12);
                SelectObject(mem_dc, ob);
                SelectObject(mem_dc, op);
                let _ = DeleteObject(p_brush);
                let _ = DeleteObject(p_pen);

                SetBkMode(mem_dc, TRANSPARENT);
                SetTextColor(mem_dc, windows::Win32::Foundation::COLORREF(0x00EBE6E6));
                let mut hint_w_str = to_wide(" Drag to snip region  •  Esc to cancel ");
                DrawTextW(mem_dc, &mut hint_w_str, &mut pill_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }

            SelectObject(black_dc, old_black);
            let _ = DeleteObject(black_bmp);
            let _ = DeleteDC(black_dc);

            let _ = BitBlt(hdc, 0, 0, vw, vh, mem_dc, 0, 0, SRCCOPY);

            SelectObject(base_dc, old_base);
            let _ = DeleteDC(base_dc);
            SelectObject(mem_dc, old_mem);
            let _ = DeleteObject(mem_bmp);
            let _ = DeleteDC(mem_dc);

            EndPaint(h_wnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut st = snip_lock().lock().unwrap();
            let pt = POINT {
                x: (l_param.0 & 0xFFFF) as i16 as i32,
                y: ((l_param.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            st.is_dragging = true;
            st.start_pt = pt;
            st.end_pt = pt;
            SetCapture(h_wnd);
            let _ = InvalidateRect(h_wnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let _ = SetCursor(LoadCursorW(None, IDC_CROSS).unwrap_or_default());
            let mut st = snip_lock().lock().unwrap();
            if st.is_dragging {
                st.end_pt = POINT {
                    x: (l_param.0 & 0xFFFF) as i16 as i32,
                    y: ((l_param.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = InvalidateRect(h_wnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (sel_rect, base_bmp, owner) = {
                let mut st = snip_lock().lock().unwrap();
                if !st.is_dragging {
                    return DefWindowProcW(h_wnd, msg, w_param, l_param);
                }
                st.is_dragging = false;
                let _ = ReleaseCapture();
                let x1 = st.start_pt.x.min(st.end_pt.x);
                let y1 = st.start_pt.y.min(st.end_pt.y);
                let x2 = st.start_pt.x.max(st.end_pt.x);
                let y2 = st.start_pt.y.max(st.end_pt.y);
                ((x1, y1, x2 - x1, y2 - y1), st.base_bmp, st.hotkey_hwnd)
            };

            let (x1, y1, sel_w, sel_h) = sel_rect;
            if sel_w > 6 && sel_h > 6 && base_bmp != 0 {
                let screen_dc = GetDC(None);
                let base_dc = CreateCompatibleDC(screen_dc);
                let old_base = SelectObject(base_dc, HGDIOBJ(base_bmp as *mut _));

                let crop_dc = CreateCompatibleDC(screen_dc);
                let crop_bmp = CreateCompatibleBitmap(screen_dc, sel_w, sel_h);
                let old_crop = SelectObject(crop_dc, crop_bmp);

                let _ = BitBlt(crop_dc, 0, 0, sel_w, sel_h, base_dc, x1, y1, SRCCOPY);

                SelectObject(crop_dc, old_crop);
                let _ = DeleteDC(crop_dc);
                SelectObject(base_dc, old_base);
                let _ = DeleteDC(base_dc);
                let _ = ReleaseDC(None, screen_dc);

                copy_hbitmap_to_clipboard(HWND(owner as *mut _), crop_bmp);
                let path = generate_filename("GhostFrame_Snip_");
                let _ = save_hbitmap_to_png(crop_bmp, sel_w, sel_h, &path);
                let _ = DeleteObject(crop_bmp);
                let _ = MessageBeep(MB_OK);
            }

            let _ = DestroyWindow(h_wnd);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let _ = DestroyWindow(h_wnd);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if w_param.0 as u16 == VK_ESCAPE.0 {
                let _ = DestroyWindow(h_wnd);
                return LRESULT(0);
            }
            DefWindowProcW(h_wnd, msg, w_param, l_param)
        }
        WM_DESTROY => {
            let mut st = snip_lock().lock().unwrap();
            if st.base_bmp != 0 {
                let _ = DeleteObject(HBITMAP(st.base_bmp as *mut _));
                st.base_bmp = 0;
            }
            st.snip_hwnd = 0;
            LRESULT(0)
        }
        _ => DefWindowProcW(h_wnd, msg, w_param, l_param),
    }
}
