use std::ffi::c_void;
use windows::Win32::Foundation::{BOOL, FALSE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, TRUE, WPARAM};
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, GetClassNameW, GetDesktopWindow, GetParent, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetWindowDisplayAffinity,
    CWPSTRUCT, GWL_STYLE, HHOOK, WINDOW_DISPLAY_AFFINITY, WM_APP, WS_POPUP,
};

pub const GHOSTFRAME_MSG_SETAFFINITY: u32 = WM_APP + 0x4748;

struct EnumProcessWindowsContext {
    process_id: u32,
    desired_affinity: u32,
    success_count: u32,
}

unsafe extern "system" fn enum_process_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumProcessWindowsContext);
    if hwnd.0.is_null() || !IsWindow(hwnd).as_bool() {
        return TRUE;
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == ctx.process_id {
        if !IsWindowVisible(hwnd).as_bool() {
            return TRUE;
        }

        // Skip message-only windows (HWND_MESSAGE == -3isize)
        if GetParent(hwnd).unwrap_or_default() == HWND(-3isize as *mut c_void) {
            return TRUE;
        }

        let mut cls_buf = [0u16; 256];
        let len = GetClassNameW(hwnd, &mut cls_buf);
        if len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return TRUE;
            }
        }

        let parent = GetParent(hwnd).unwrap_or_default();
        if !parent.0.is_null() && parent != GetDesktopWindow() {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            if (style & WS_POPUP.0) == 0 {
                return TRUE;
            }
        }

        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_ok()
            && ((rc.right - rc.left) <= 1 || (rc.bottom - rc.top) <= 1)
        {
            return TRUE;
        }

        if SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(ctx.desired_affinity)).is_ok() {
            ctx.success_count += 1;
        }
    }

    TRUE
}

#[no_mangle]
pub unsafe extern "system" fn SetAffinityDirect(hwnd: HWND, affinity: u32) -> BOOL {
    if hwnd.0.is_null() || !IsWindow(hwnd).as_bool() {
        return FALSE;
    }
    if SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(affinity)).is_ok() {
        TRUE
    } else {
        FALSE
    }
}

#[no_mangle]
pub unsafe extern "system" fn GhostFrameCallWndProc(
    ncode: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if ncode >= 0 && lparam.0 != 0 {
        let msg = &*(lparam.0 as *const CWPSTRUCT);
        if msg.message == GHOSTFRAME_MSG_SETAFFINITY {
            let affinity = msg.wParam.0 as u32;
            if !msg.hwnd.0.is_null() && IsWindow(msg.hwnd).as_bool() {
                let _ = SetWindowDisplayAffinity(msg.hwnd, WINDOW_DISPLAY_AFFINITY(affinity));
            }

            if msg.lParam.0 == 1 {
                let mut ctx = EnumProcessWindowsContext {
                    process_id: GetCurrentProcessId(),
                    desired_affinity: affinity,
                    success_count: 0,
                };
                let _ = EnumWindows(
                    Some(enum_process_windows_cb),
                    LPARAM(&mut ctx as *mut _ as isize),
                );
            }
        }
    }
    CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(
    hinst_dll: HINSTANCE,
    fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    if fdw_reason == 1 /* DLL_PROCESS_ATTACH */ {
        let _ = DisableThreadLibraryCalls(hinst_dll);
    }
    TRUE
}
