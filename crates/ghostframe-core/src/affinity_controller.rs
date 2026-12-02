use std::collections::HashSet;
use std::env;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowThreadProcessId, IsWindow, SetWindowDisplayAffinity,
    WINDOW_DISPLAY_AFFINITY,
};

use crate::taskbar_overlay::TaskbarOverlayManager;
use crate::window_manager::{WindowInfo, WindowManager, WDA_EXCLUDEFROMCAPTURE_FLAG, WDA_NONE_FLAG};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct AffinityState {
    excluded_windows: HashSet<u64>,
    excluded_pids: HashSet<u32>,
    is_focus_mode: bool,
    focused_pid: u32,
    focused_proc_name: String,
    snipping_tool_active: bool,
    snipping_hwnd: u64,
}

pub struct AffinityController {
    state: Mutex<AffinityState>,
}

impl AffinityController {
    pub fn new() -> Self {
        TaskbarOverlayManager::initialize();
        Self {
            state: Mutex::new(AffinityState {
                excluded_windows: HashSet::new(),
                excluded_pids: HashSet::new(),
                is_focus_mode: false,
                focused_pid: 0,
                focused_proc_name: String::new(),
                snipping_tool_active: false,
                snipping_hwnd: 0,
            }),
        }
    }

    fn helper_executable_path() -> PathBuf {
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));

        for candidate in [
            exe_dir.join("ghostframe-helper64.exe"),
            exe_dir.join("bin").join("ghostframe-helper64.exe"),
            PathBuf::from(".\\ghostframe-helper64.exe"),
            PathBuf::from(".\\bin\\ghostframe-helper64.exe"),
        ] {
            if candidate.exists() {
                return candidate;
            }
        }
        exe_dir.join("ghostframe-helper64.exe")
    }

    fn execute_helper(pid: u32, hwnd: u64, affinity: u32) -> bool {
        let helper = Self::helper_executable_path();
        if !helper.exists() {
            return false;
        }

        let mut cmd = Command::new(&helper);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.arg("--pid").arg(pid.to_string());
        if hwnd != 0 {
            cmd.arg("--hwnd").arg(format!("0x{:X}", hwnd));
        }
        cmd.arg("--affinity").arg(affinity.to_string());

        match cmd.output() {
            Ok(out) => out.status.success(),
            Err(_) => false,
        }
    }

    pub fn set_window_excluded(&self, hwnd_val: u64, exclude: bool) -> bool {
        let hwnd = HWND(hwnd_val as *mut _);
        if hwnd.0.is_null() || unsafe { !IsWindow(hwnd).as_bool() } {
            return false;
        }

        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return false;
        }

        let target_affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE_FLAG
        } else {
            WDA_NONE_FLAG
        };

        let my_pid = unsafe { GetCurrentProcessId() };
        let success = if pid == my_pid {
            unsafe { SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(target_affinity)).is_ok() }
        } else {
            Self::execute_helper(pid, hwnd_val, target_affinity)
        };

        if success {
            let mut st = self.state.lock().unwrap();
            if exclude {
                st.excluded_windows.insert(hwnd_val);
                st.excluded_pids.insert(pid);
                if TaskbarOverlayManager::is_enabled() {
                    TaskbarOverlayManager::cloak_window_taskbar_icon(hwnd_val);
                }
            } else {
                st.excluded_windows.remove(&hwnd_val);
                TaskbarOverlayManager::restore_window_taskbar_icon(hwnd_val);
                let has_other = st.excluded_windows.iter().any(|&w| {
                    let mut wpid: u32 = 0;
                    unsafe {
                        GetWindowThreadProcessId(HWND(w as *mut _), Some(&mut wpid));
                    }
                    wpid == pid
                });
                if !has_other {
                    st.excluded_pids.remove(&pid);
                }
            }
        }
        success
    }

    pub fn set_process_excluded(&self, pid: u32, exclude: bool) -> bool {
        if pid == 0 {
            return false;
        }
        let target_affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE_FLAG
        } else {
            WDA_NONE_FLAG
        };
        let my_pid = unsafe { GetCurrentProcessId() };
        let success = if pid == my_pid {
            true
        } else {
            Self::execute_helper(pid, 0, target_affinity)
        };
        if success {
            let mut st = self.state.lock().unwrap();
            if exclude {
                st.excluded_pids.insert(pid);
            } else {
                st.excluded_pids.remove(&pid);
            }
        }
        success
    }

    pub fn is_tracked_excluded(&self, hwnd_val: u64) -> bool {
        self.state.lock().unwrap().excluded_windows.contains(&hwnd_val)
    }

    pub fn is_process_excluded(&self, pid: u32) -> bool {
        self.state.lock().unwrap().excluded_pids.contains(&pid)
    }

    pub fn restore_all_windows(&self) {
        let (windows, pids) = {
            let mut st = self.state.lock().unwrap();
            let w: Vec<u64> = st.excluded_windows.drain().collect();
            let p: Vec<u32> = st.excluded_pids.drain().collect();
            st.is_focus_mode = false;
            st.focused_pid = 0;
            st.focused_proc_name.clear();
            (w, p)
        };

        let my_pid = unsafe { GetCurrentProcessId() };
        for hwnd_val in windows {
            let hwnd = HWND(hwnd_val as *mut _);
            if unsafe { IsWindow(hwnd).as_bool() } {
                let mut pid: u32 = 0;
                unsafe {
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                }
                if pid == my_pid {
                    unsafe {
                        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_NONE_FLAG));
                    }
                }
            }
        }

        for pid in pids {
            if pid != 0 && pid != my_pid {
                Self::execute_helper(pid, 0, WDA_NONE_FLAG);
            }
        }

        TaskbarOverlayManager::restore_all();
    }

    pub fn enter_focus_mode(&self, target_pid: u32, target_proc_name: &str, all_windows: &[WindowInfo]) -> bool {
        if target_pid == 0 {
            return false;
        }
        self.restore_all_windows();

        let my_pid = unsafe { GetCurrentProcessId() };
        let mut pids_to_exclude = HashSet::new();

        {
            let mut st = self.state.lock().unwrap();
            st.is_focus_mode = true;
            st.focused_pid = target_pid;
            st.focused_proc_name = target_proc_name.to_string();

            for win in all_windows {
                if win.process_id == target_pid || win.process_id == my_pid {
                    continue;
                }
                if win.process_id == 0 || win.process_id == 4 {
                    continue;
                }
                if WindowManager::is_system_process(&win.process_name) {
                    continue;
                }
                pids_to_exclude.insert(win.process_id);
                st.excluded_windows.insert(win.hwnd);
            }
        }

        let mut succeeded_pids = Vec::new();
        for pid in pids_to_exclude {
            if Self::execute_helper(pid, 0, WDA_EXCLUDEFROMCAPTURE_FLAG) {
                succeeded_pids.push(pid);
            }
        }

        let mut st = self.state.lock().unwrap();
        for pid in succeeded_pids {
            st.excluded_pids.insert(pid);
        }
        true
    }

    pub fn exit_focus_mode(&self) -> bool {
        self.restore_all_windows();
        true
    }

    pub fn is_focus_mode_active(&self) -> bool {
        self.state.lock().unwrap().is_focus_mode
    }

    pub fn focused_pid(&self) -> u32 {
        self.state.lock().unwrap().focused_pid
    }

    pub fn focused_process_name(&self) -> String {
        self.state.lock().unwrap().focused_proc_name.clone()
    }

    pub fn set_taskbar_icon_cloaking_enabled(&self, enable: bool) {
        TaskbarOverlayManager::set_enabled(enable);
        if enable {
            let windows: Vec<u64> = self
                .state
                .lock()
                .unwrap()
                .excluded_windows
                .iter()
                .copied()
                .collect();
            for h in windows {
                if unsafe { IsWindow(HWND(h as *mut _)).as_bool() } {
                    TaskbarOverlayManager::cloak_window_taskbar_icon(h);
                }
            }
        } else {
            TaskbarOverlayManager::restore_all();
        }
    }

    pub fn is_taskbar_icon_cloaking_enabled(&self) -> bool {
        TaskbarOverlayManager::is_enabled()
    }

    pub fn set_full_taskbar_cloaked(&self, cloak: bool) -> bool {
        let target_affinity = if cloak {
            WDA_EXCLUDEFROMCAPTURE_FLAG
        } else {
            WDA_NONE_FLAG
        };
        let mut any_success = false;

        for cls in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let h_tray = unsafe { FindWindowW(cls, None).unwrap_or_default() };
            if !h_tray.0.is_null() && unsafe { IsWindow(h_tray).as_bool() } {
                let mut pid: u32 = 0;
                unsafe {
                    GetWindowThreadProcessId(h_tray, Some(&mut pid));
                }
                if pid != 0 && Self::execute_helper(pid, h_tray.0 as u64, target_affinity) {
                    any_success = true;
                }
            }
        }

        TaskbarOverlayManager::set_full_taskbar_cloaked(cloak);
        any_success
    }

    pub fn is_full_taskbar_cloaked(&self) -> bool {
        TaskbarOverlayManager::is_full_taskbar_cloaked()
    }

    pub fn update(&self) {
        TaskbarOverlayManager::update();

        let should_restore = {
            let mut st = self.state.lock().unwrap();
            if st.snipping_tool_active {
                let h = HWND(st.snipping_hwnd as *mut _);
                if h.0.is_null() || unsafe { !IsWindow(h).as_bool() } {
                    st.snipping_tool_active = false;
                    st.snipping_hwnd = 0;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };

        if should_restore {
            self.restore_all_affinity_after_capture();
        }
    }

    pub fn lift_all_affinity_temporarily(&self) {
        let windows: Vec<u64> = self
            .state
            .lock()
            .unwrap()
            .excluded_windows
            .iter()
            .copied()
            .collect();
        let my_pid = unsafe { GetCurrentProcessId() };
        for h_val in windows {
            let hwnd = HWND(h_val as *mut _);
            if unsafe { IsWindow(hwnd).as_bool() } {
                let mut pid: u32 = 0;
                unsafe {
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                }
                if pid == my_pid {
                    unsafe {
                        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_NONE_FLAG));
                    }
                } else {
                    Self::execute_helper(pid, h_val, WDA_NONE_FLAG);
                }
            }
        }
    }

    pub fn restore_all_affinity_after_capture(&self) {
        let windows: Vec<u64> = self
            .state
            .lock()
            .unwrap()
            .excluded_windows
            .iter()
            .copied()
            .collect();
        let my_pid = unsafe { GetCurrentProcessId() };
        for h_val in windows {
            let hwnd = HWND(h_val as *mut _);
            if unsafe { IsWindow(hwnd).as_bool() } {
                let mut pid: u32 = 0;
                unsafe {
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                }
                if pid == my_pid {
                    unsafe {
                        let _ = SetWindowDisplayAffinity(
                            hwnd,
                            WINDOW_DISPLAY_AFFINITY(WDA_EXCLUDEFROMCAPTURE_FLAG),
                        );
                    }
                } else {
                    Self::execute_helper(pid, h_val, WDA_EXCLUDEFROMCAPTURE_FLAG);
                }
            }
        }
    }

    pub fn on_snipping_tool_opened(&self, hwnd_val: u64) {
        let should_lift = {
            let mut st = self.state.lock().unwrap();
            if !st.snipping_tool_active {
                st.snipping_tool_active = true;
                st.snipping_hwnd = hwnd_val;
                true
            } else {
                false
            }
        };
        if should_lift {
            self.lift_all_affinity_temporarily();
        }
    }
}

impl Default for AffinityController {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AffinityController {
    fn drop(&mut self) {
        self.restore_all_windows();
        TaskbarOverlayManager::shutdown();
    }
}
