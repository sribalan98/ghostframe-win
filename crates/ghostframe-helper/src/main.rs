use std::env;
use std::ffi::c_void;
use std::path::PathBuf;
use windows::core::{PCWSTR, s};
use windows::Win32::Foundation::{BOOL, FreeLibrary, GetLastError, HMODULE, HWND, LPARAM, TRUE, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetDesktopWindow, GetParent, GetWindowThreadProcessId, IsWindow,
    SendMessageTimeoutW, SetWindowsHookExW, UnhookWindowsHookEx, HOOKPROC, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, WH_CALLWNDPROC, WM_APP,
};

const WDA_EXCLUDEFROMCAPTURE_FLAG: u32 = 0x0000_0011;
const GHOSTFRAME_MSG_SETAFFINITY: u32 = WM_APP + 0x4748;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn find_hook_module_path() -> PathBuf {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    for name in [
        "ghostframe-hook64.dll",
        "ghostframe_hook.dll",
        "ghostframe-payload64.dll",
    ] {
        let p = exe_dir.join(name);
        if p.exists() {
            return p;
        }
    }
    exe_dir.join("ghostframe-hook64.dll")
}

unsafe fn apply_via_windows_hook(target_hwnd: HWND, affinity: u32, cascade: bool) -> Result<(), u32> {
    if target_hwnd.0.is_null() || !IsWindow(target_hwnd).as_bool() {
        return Err(1400); // ERROR_INVALID_WINDOW_HANDLE
    }

    let mut pid: u32 = 0;
    let tid = GetWindowThreadProcessId(target_hwnd, Some(&mut pid));
    if tid == 0 {
        return Err(GetLastError().0);
    }

    let mod_path = find_hook_module_path();
    let wide_path = to_wide(&mod_path.to_string_lossy());
    let h_module: HMODULE = LoadLibraryW(PCWSTR(wide_path.as_ptr())).map_err(|e| e.code().0 as u32)?;

    let proc_addr = GetProcAddress(h_module, s!("GhostFrameCallWndProc"));
    let Some(proc_fn) = proc_addr else {
        let err = GetLastError().0;
        let _ = FreeLibrary(h_module);
        return Err(err);
    };

    let hook_proc: HOOKPROC = Some(std::mem::transmute(proc_fn));
    let Ok(h_hook) = SetWindowsHookExW(WH_CALLWNDPROC, hook_proc, h_module, tid) else {
        let err = GetLastError().0;
        let _ = FreeLibrary(h_module);
        return Err(err);
    };

    let mut dw_result: usize = 0;
    let lres = SendMessageTimeoutW(
        target_hwnd,
        GHOSTFRAME_MSG_SETAFFINITY,
        WPARAM(affinity as usize),
        LPARAM(if cascade { 1 } else { 0 }),
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        2000,
        Some(&mut dw_result),
    );

    let _ = UnhookWindowsHookEx(h_hook);
    let _ = FreeLibrary(h_module);

    if lres.0 == 0 {
        return Err(GetLastError().0);
    }
    Ok(())
}

struct TargetPidHookCtx {
    target_pid: u32,
    affinity: u32,
    h_module: HMODULE,
    hook_proc: HOOKPROC,
    success_count: i32,
}

unsafe extern "system" fn enum_windows_for_pid_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut TargetPidHookCtx);
    if hwnd.0.is_null() || !IsWindow(hwnd).as_bool() {
        return TRUE;
    }

    let mut win_pid: u32 = 0;
    let tid = GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
    if win_pid == ctx.target_pid && tid != 0 {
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
        if parent.0.is_null() || parent == GetDesktopWindow() {
            if let Ok(h_hook) = SetWindowsHookExW(WH_CALLWNDPROC, ctx.hook_proc, ctx.h_module, tid)
            {
                let mut dw_result: usize = 0;
                let lres = SendMessageTimeoutW(
                    hwnd,
                    GHOSTFRAME_MSG_SETAFFINITY,
                    WPARAM(ctx.affinity as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    1500,
                    Some(&mut dw_result),
                );
                let _ = UnhookWindowsHookEx(h_hook);
                if lres.0 != 0 {
                    ctx.success_count += 1;
                }
            }
        }
    }
    TRUE
}

unsafe fn apply_to_process_windows_via_hook(pid: u32, affinity: u32) -> Result<(), u32> {
    if pid == 0 {
        return Err(87); // ERROR_INVALID_PARAMETER
    }

    let mod_path = find_hook_module_path();
    let wide_path = to_wide(&mod_path.to_string_lossy());
    let h_module: HMODULE = LoadLibraryW(PCWSTR(wide_path.as_ptr())).map_err(|e| e.code().0 as u32)?;

    let proc_addr = GetProcAddress(h_module, s!("GhostFrameCallWndProc"));
    let Some(proc_fn) = proc_addr else {
        let err = GetLastError().0;
        let _ = FreeLibrary(h_module);
        return Err(err);
    };

    let hook_proc: HOOKPROC = Some(std::mem::transmute(proc_fn));
    let mut ctx = TargetPidHookCtx {
        target_pid: pid,
        affinity,
        h_module,
        hook_proc,
        success_count: 0,
    };

    let _ = EnumWindows(
        Some(enum_windows_for_pid_cb),
        LPARAM(&mut ctx as *mut _ as isize),
    );
    let _ = FreeLibrary(h_module);

    if ctx.success_count > 0 {
        Ok(())
    } else {
        Err(1168) // ERROR_NOT_FOUND
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut target_pid: u32 = 0;
    let mut target_hwnd: HWND = HWND::default();
    let mut desired_affinity: u32 = WDA_EXCLUDEFROMCAPTURE_FLAG;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" if i + 1 < args.len() => {
                i += 1;
                target_pid = args[i].parse().unwrap_or(0);
            }
            "--hwnd" if i + 1 < args.len() => {
                i += 1;
                let hex_str = args[i].trim_start_matches("0x").trim_start_matches("0X");
                if let Ok(val) = usize::from_str_radix(hex_str, 16) {
                    target_hwnd = HWND(val as *mut c_void);
                }
            }
            "--affinity" if i + 1 < args.len() => {
                i += 1;
                desired_affinity = args[i].parse().unwrap_or(WDA_EXCLUDEFROMCAPTURE_FLAG);
            }
            _ => {}
        }
        i += 1;
    }

    if target_pid == 0 && !target_hwnd.0.is_null() {
        unsafe {
            GetWindowThreadProcessId(target_hwnd, Some(&mut target_pid));
        }
    }

    if target_pid == 0 && target_hwnd.0.is_null() {
        println!(
            "Usage: ghostframe-helper64.exe --pid <PID> [--hwnd <0xHWND>] [--affinity <0|17>]"
        );
        std::process::exit(1);
    }

    let res = unsafe {
        if !target_hwnd.0.is_null() && IsWindow(target_hwnd).as_bool() {
            match apply_via_windows_hook(target_hwnd, desired_affinity, false) {
                Ok(()) => Ok(()),
                Err(e) => {
                    if target_pid != 0 {
                        apply_to_process_windows_via_hook(target_pid, desired_affinity)
                    } else {
                        Err(e)
                    }
                }
            }
        } else if target_pid != 0 {
            apply_to_process_windows_via_hook(target_pid, desired_affinity)
        } else {
            Err(87)
        }
    };

    match res {
        Ok(()) => {
            println!(
                "[SUCCESS] Affinity {} applied to PID {} HWND 0x{:X}",
                desired_affinity, target_pid, target_hwnd.0 as usize
            );
        }
        Err(err) => {
            eprintln!("[FAILED] Could not apply affinity. LastError: {}", err);
            std::process::exit(if err != 0 { err as i32 } else { 2 });
        }
    }
}
