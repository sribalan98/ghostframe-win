use std::sync::{Mutex, OnceLock};
use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_INHERITED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowDisplayAffinity, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, CHILDID_SELF,
    EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, GWL_EXSTYLE, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

pub const WDA_NONE_FLAG: u32 = 0x0000_0000;
pub const WDA_EXCLUDEFROMCAPTURE_FLAG: u32 = 0x0000_0011;

#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub hwnd: u64,
    pub process_id: u32,
    pub process_name: String,
    pub executable_path: String,
    pub window_title: String,
    pub current_affinity: u32,
    pub is_excluded_from_capture: bool,
}

type WindowCreatedCallback = Box<dyn Fn(u64, u32, &str) + Send + Sync>;

static EVENT_CALLBACK: OnceLock<Mutex<Option<WindowCreatedCallback>>> = OnceLock::new();

pub struct WindowManager {
    hook_handle: Option<HWINEVENTHOOK>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self { hook_handle: None }
    }

    pub fn get_affinity(hwnd_val: u64) -> u32 {
        let hwnd = HWND(hwnd_val as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(hwnd).as_bool() } {
            return 0;
        }
        let mut affinity: u32 = 0;
        if unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity).is_ok() } {
            affinity
        } else {
            0
        }
    }

    pub fn is_excluded(hwnd_val: u64) -> bool {
        Self::get_affinity(hwnd_val) == WDA_EXCLUDEFROMCAPTURE_FLAG
    }

    pub fn get_process_name(pid: u32) -> (String, String) {
        if pid == 0 {
            return (String::new(), String::new());
        }
        unsafe {
            let Ok(h_proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return (String::new(), String::new());
            };
            let mut buf = [0u16; 512];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                h_proc,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut size,
            );
            let _ = CloseHandle(h_proc);
            if ok.is_ok() && size > 0 {
                let full = String::from_utf16_lossy(&buf[..size as usize]);
                let name = full
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&full)
                    .to_string();
                (name, full)
            } else {
                (String::new(), String::new())
            }
        }
    }

    pub fn is_system_process(proc_name: &str) -> bool {
        if proc_name.is_empty() {
            return true;
        }
        matches!(
            proc_name.to_lowercase().as_str(),
            "explorer.exe"
                | "dwm.exe"
                | "applicationframehost.exe"
                | "shellexperiencehost.exe"
                | "startmenuexperiencehost.exe"
                | "searchhost.exe"
                | "searchapp.exe"
                | "textinputhost.exe"
                | "systemsettings.exe"
                | "systemsettingsadminflows.exe"
                | "lockapp.exe"
                | "screenclippinghost.exe"
                | "snippingtool.exe"
                | "taskmgr.exe"
                | "csrss.exe"
                | "services.exe"
                | "lsass.exe"
                | "smss.exe"
                | "wininit.exe"
                | "winlogon.exe"
                | "fontdrvhost.exe"
                | "ctfmon.exe"
                | "conhost.exe"
                | "audiodg.exe"
                | "widgetboard.exe"
                | "widgetservice.exe"
                | "shellhost.exe"
                | "sihost.exe"
                | "crossdeviceresume.exe"
                | "useroobebroker.exe"
                | "securityhealthsystray.exe"
                | "securityhealthservice.exe"
                | "spoolsv.exe"
        )
    }

    pub fn is_system_window_class(hwnd: HWND) -> bool {
        if hwnd.0.is_null() || unsafe { !IsWindow(hwnd).as_bool() } {
            return true;
        }
        let mut cls_buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
        if len <= 0 {
            return false;
        }
        let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
        matches!(
            cls.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "Windows.UI.Core.CoreWindow"
                | "DV2ControlHost"
                | "Button"
                | "TopLevelWindowForOverflowXamlIsland"
                | "XamlExplorerHostIslandWindow"
                | "GhostFrame_TaskbarDock"
                | "GhostFrame_FloatingIslandDock"
                | "GhostFrame_SnipOverlay"
                | "DummyDWMListenerWindow"
        )
    }

    pub fn is_candidate_window(hwnd: HWND) -> bool {
        unsafe {
            if hwnd.0.is_null() || !IsWindow(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
                return false;
            }

            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0 {
                return false;
            }
            if (ex_style & WS_EX_TRANSPARENT.0) != 0 {
                return false;
            }

            let mut cloaked: i32 = 0;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut _ as *mut _,
                std::mem::size_of::<i32>() as u32,
            )
            .is_ok()
                && cloaked != 0
                && (cloaked as u32) != DWM_CLOAKED_INHERITED
            {
                return false;
            }

            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok()
                && ((rc.right - rc.left) <= 40 || (rc.bottom - rc.top) <= 40)
            {
                return false;
            }

            if Self::is_system_window_class(hwnd) {
                return false;
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == 4 {
                return false;
            }

            let (proc_name, _) = Self::get_process_name(pid);
            if Self::is_system_process(&proc_name) {
                return false;
            }

            let mut title_buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, &mut title_buf);
            if len <= 0 {
                return false;
            }
            let title = String::from_utf16_lossy(&title_buf[..len as usize]);
            if matches!(
                title.as_str(),
                "Program Manager"
                    | "Settings"
                    | "Windows Input Experience"
                    | "Desktop Window Manager"
                    | "Windows Shell Experience Host"
            ) {
                return false;
            }

            true
        }
    }

    pub fn get_active_windows(&self) -> Vec<WindowInfo> {
        let mut windows = Vec::new();
        unsafe {
            let _ = EnumWindows(
                Some(enum_windows_proc),
                LPARAM(&mut windows as *mut _ as isize),
            );
        }
        windows
    }

    pub fn start_event_hook<F>(&mut self, callback: F) -> bool
    where
        F: Fn(u64, u32, &str) + Send + Sync + 'static,
    {
        self.stop_event_hook();
        let lock = EVENT_CALLBACK.get_or_init(|| Mutex::new(None));
        *lock.lock().unwrap() = Some(Box::new(callback));

        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_SHOW,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !hook.is_invalid() {
            self.hook_handle = Some(hook);
            true
        } else {
            false
        }
    }

    pub fn stop_event_hook(&mut self) {
        if let Some(hook) = self.hook_handle.take() {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        if let Some(lock) = EVENT_CALLBACK.get() {
            *lock.lock().unwrap() = None;
        }
    }
}

impl Default for WindowManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WindowManager {
    fn drop(&mut self) {
        self.stop_event_hook();
    }
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<WindowInfo>);
    if !WindowManager::is_candidate_window(hwnd) {
        return TRUE;
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return TRUE;
    }

    let mut title_buf = [0u16; 512];
    let len = GetWindowTextW(hwnd, &mut title_buf);
    let title = if len > 0 {
        String::from_utf16_lossy(&title_buf[..len as usize])
    } else {
        String::new()
    };

    let (proc_name, exe_path) = WindowManager::get_process_name(pid);
    let hwnd_val = hwnd.0 as u64;
    let affinity = WindowManager::get_affinity(hwnd_val);

    list.push(WindowInfo {
        hwnd: hwnd_val,
        process_id: pid,
        process_name: proc_name,
        executable_path: exe_path,
        window_title: title,
        current_affinity: affinity,
        is_excluded_from_capture: affinity == WDA_EXCLUDEFROMCAPTURE_FLAG,
    });
    TRUE
}

unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.0.is_null() {
        return;
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return;
    }

    let (proc_name, _) = WindowManager::get_process_name(pid);
    let lower = proc_name.to_lowercase();
    let is_snip = matches!(
        lower.as_str(),
        "screenclippinghost.exe" | "snippingtool.exe" | "snippingtoolhost.exe"
    );

    if is_snip || WindowManager::is_candidate_window(hwnd) {
        if let Some(lock) = EVENT_CALLBACK.get() {
            if let Some(cb) = lock.lock().unwrap().as_ref() {
                cb(hwnd.0 as u64, pid, &proc_name);
            }
        }
    }
}
