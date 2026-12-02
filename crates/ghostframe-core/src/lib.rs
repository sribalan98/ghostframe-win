pub mod affinity_controller;
pub mod config_manager;
pub mod screenshot_manager;
pub mod taskbar_overlay;
pub mod window_manager;

use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, TRUE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadIconW,
    RegisterClassExW, SendMessageW, SetWindowLongPtrW, GWLP_USERDATA, HWND_MESSAGE, ICON_BIG,
    ICON_SMALL, WM_HOTKEY, WM_SETICON, WNDCLASSEXW,
};

pub use affinity_controller::AffinityController;
pub use config_manager::ConfigManager;
pub use screenshot_manager::ScreenshotManager;
pub use taskbar_overlay::TaskbarOverlayManager;
pub use window_manager::{WindowInfo, WindowManager};

pub fn init_window_style(main_hwnd: u64) {
    let hwnd = HWND(main_hwnd as *mut c_void);
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let h_inst = GetModuleHandleW(None).unwrap_or_default();
        if let Ok(h_icon) = LoadIconW(HINSTANCE(h_inst.0), windows::core::PCWSTR(1 as *const u16)) {
            SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(h_icon.0 as isize));
            SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(h_icon.0 as isize));
        }
        // DWMWA_USE_IMMERSIVE_DARK_MODE = 20
        let dark_mode: BOOL = TRUE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(20),
            &dark_mode as *const _ as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
        // DWMWA_SYSTEMBACKDROP_TYPE = 38, DWMSBT_TRANSIENTWINDOW = 3
        let backdrop: u32 = 3;
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(38),
            &backdrop as *const _ as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

struct HotkeySinkData {
    affinity_ctrl: Arc<AffinityController>,
    pending_notice: Mutex<Option<String>>,
}

unsafe extern "system" fn hotkey_wnd_proc(
    h_wnd: HWND,
    msg: u32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if msg == WM_HOTKEY {
        let ptr = GetWindowLongPtrW(h_wnd, GWLP_USERDATA) as *const HotkeySinkData;
        if !ptr.is_null() {
            let data = &*ptr;
            if let Some(notice) = ScreenshotManager::handle_hotkey(w_param.0, &data.affinity_ctrl) {
                *data.pending_notice.lock().unwrap() = Some(notice);
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(h_wnd, msg, w_param, l_param)
}

pub struct GhostFrameEngine {
    pub main_hwnd: u64,
    pub win_mgr: WindowManager,
    pub affinity_ctrl: Arc<AffinityController>,
    pub config_mgr: Arc<ConfigManager>,
    hotkey_hwnd: isize,
    hotkey_sink: Box<HotkeySinkData>,
}

impl GhostFrameEngine {
    pub fn new(main_hwnd: u64) -> Self {
        init_window_style(main_hwnd);

        let affinity_ctrl = Arc::new(AffinityController::new());
        let config_mgr = Arc::new(ConfigManager::new());
        let mut win_mgr = WindowManager::new();

        let aff_clone = Arc::clone(&affinity_ctrl);
        let cfg_clone = Arc::clone(&config_mgr);
        let my_pid = unsafe { GetCurrentProcessId() };

        win_mgr.start_event_hook(move |new_hwnd, pid, proc_name| {
            let lower = proc_name.to_lowercase();
            if matches!(
                lower.as_str(),
                "screenclippinghost.exe" | "snippingtool.exe" | "snippingtoolhost.exe"
            ) {
                aff_clone.on_snipping_tool_opened(new_hwnd);
                return;
            }
            if WindowManager::is_system_process(proc_name) {
                return;
            }
            if aff_clone.is_focus_mode_active() {
                if pid != aff_clone.focused_pid() && pid != my_pid {
                    aff_clone.set_window_excluded(new_hwnd, true);
                }
            } else if aff_clone.is_process_excluded(pid) || cfg_clone.should_auto_exclude(proc_name)
            {
                aff_clone.set_window_excluded(new_hwnd, true);
            }
        });

        let hotkey_sink = Box::new(HotkeySinkData {
            affinity_ctrl: Arc::clone(&affinity_ctrl),
            pending_notice: Mutex::new(None),
        });

        let hotkey_hwnd = unsafe {
            let h_inst = GetModuleHandleW(None).unwrap_or_default();
            let cls = w!("GhostFrame_RustHotkeySink");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(hotkey_wnd_proc),
                hInstance: HINSTANCE(h_inst.0),
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let h = CreateWindowExW(
                Default::default(),
                cls,
                w!("GhostFrame Hotkey Sink"),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                HINSTANCE(h_inst.0),
                None,
            )
            .unwrap_or_default();
            if !h.0.is_null() {
                SetWindowLongPtrW(h, GWLP_USERDATA, &*hotkey_sink as *const HotkeySinkData as isize);
            }
            h.0 as isize
        };

        ScreenshotManager::initialize(hotkey_hwnd as u64, Arc::clone(&affinity_ctrl));

        Self {
            main_hwnd,
            win_mgr,
            affinity_ctrl,
            config_mgr,
            hotkey_hwnd,
            hotkey_sink,
        }
    }

    pub fn tick(&self) {
        self.affinity_ctrl.update();
    }

    pub fn poll_hotkey_notice(&self) -> Option<String> {
        self.hotkey_sink.pending_notice.lock().unwrap().take()
    }

    pub fn current_pid(&self) -> u32 {
        unsafe { GetCurrentProcessId() }
    }

    pub fn active_windows(&self) -> Vec<WindowInfo> {
        self.win_mgr.get_active_windows()
    }

    pub fn apply_auto_rules(&self) {
        let windows = self.win_mgr.get_active_windows();
        let my_pid = self.current_pid();
        if self.affinity_ctrl.is_focus_mode_active() {
            let target_pid = self.affinity_ctrl.focused_pid();
            for win in &windows {
                if win.process_id == target_pid || win.process_id == my_pid {
                    continue;
                }
                if WindowManager::is_system_process(&win.process_name) {
                    continue;
                }
                if !win.is_excluded_from_capture
                    && !self.affinity_ctrl.is_process_excluded(win.process_id)
                {
                    self.affinity_ctrl.set_window_excluded(win.hwnd, true);
                }
            }
        } else {
            for win in &windows {
                if !win.is_excluded_from_capture
                    && self.config_mgr.should_auto_exclude(&win.process_name)
                {
                    self.affinity_ctrl.set_window_excluded(win.hwnd, true);
                }
            }
        }
    }
}

impl Drop for GhostFrameEngine {
    fn drop(&mut self) {
        ScreenshotManager::shutdown();
        self.win_mgr.stop_event_hook();
        self.affinity_ctrl.restore_all_windows();
        if self.hotkey_hwnd != 0 {
            unsafe {
                let _ = DestroyWindow(HWND(self.hotkey_hwnd as *mut c_void));
            }
            self.hotkey_hwnd = 0;
        }
    }
}
