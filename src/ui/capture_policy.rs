//! 控制截屏与全局贴图快捷键，保留已有贴图。
use super::win32_ui::{
    ClientToScreen, GetClassNameW, GetClientRect, GetCurrentProcessId, GetForegroundWindow,
    GetMonitorInfoW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, MonitorFromWindow,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, POINT, RECT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapturePolicy {
    pub enabled: bool,
    pub pause_fullscreen: bool,
    pub pause_pin_fullscreen: bool,
}

impl Default for CapturePolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            pause_fullscreen: false,
            pause_pin_fullscreen: true,
        }
    }
}

impl CapturePolicy {
    pub fn watching(self) -> bool {
        self.pause_pin_fullscreen || (self.enabled && self.pause_fullscreen)
    }
    pub fn hotkeys(self) -> (bool, bool) {
        self.states(self.watching() && foreground_fullscreen())
    }
    fn states(self, fullscreen: bool) -> (bool, bool) {
        (self.allows(|| fullscreen), !self.pause_pin_fullscreen || !fullscreen)
    }
    pub fn pin_allowed(self) -> bool {
        !self.pause_pin_fullscreen || !foreground_fullscreen()
    }
    pub fn allowed(self) -> bool {
        self.allows(foreground_fullscreen)
    }
    fn allows(self, fullscreen: impl FnOnce() -> bool) -> bool {
        self.enabled && (!self.pause_fullscreen || !fullscreen())
    }
}

// 比较客户区与完整显示器，而非去掉任务栏后的工作区。最大化窗口的标题栏不会算入客户区。
fn covers_monitor(client: RECT, screen: RECT) -> bool {
    screen.right > screen.left
        && screen.bottom > screen.top
        && client.left <= screen.left
        && client.top <= screen.top
        && client.right >= screen.right
        && client.bottom >= screen.bottom
}

fn shell_window(class: &str) -> bool {
    matches!(
        class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn foreground_fullscreen() -> bool {
    // SAFETY: 无跨进程指针传递。前台窗口若在查询期间消失，任何失败都视为非全屏。
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return false;
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let mut class = [0u16; 128];
        let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if n <= 0 || shell_window(&String::from_utf16_lossy(&class[..n as usize])) {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let mut client = RECT::default();
        if GetClientRect(hwnd, &mut client) == 0 {
            return false;
        }
        let mut origin = POINT::default();
        if ClientToScreen(hwnd, &mut origin) == 0 {
            return false;
        }
        client.left = origin.x;
        client.top = origin.y;
        client.right = client.right.saturating_add(origin.x);
        client.bottom = client.bottom.saturating_add(origin.y);
        covers_monitor(client, info.rcMonitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_pause_is_independent() {
        let mut policy = CapturePolicy::default();
        assert_eq!(policy.states(true), (true, false));
        assert_eq!(policy.states(false), (true, true));
        policy.enabled = false;
        assert!(policy.watching());
        assert_eq!(policy.states(true), (false, false));
        assert_eq!(policy.states(false), (false, true));
        policy.enabled = true;
        policy.pause_fullscreen = true;
        policy.pause_pin_fullscreen = false;
        assert_eq!(policy.states(true), (false, true));
    }
    #[test]
    fn only_query_foreground_when_needed() {
        let mut policy = CapturePolicy {
            pause_pin_fullscreen: false,
            ..Default::default()
        };
        assert!(policy.allows(|| panic!()));
        policy.pause_fullscreen = true;
        assert!(policy.watching());
        assert!(!policy.allows(|| true));
        assert!(policy.allows(|| false));
        policy.enabled = false;
        assert!(!policy.watching());
        assert!(!policy.allows(|| panic!()));
        policy.pause_fullscreen = false;
        assert!(!policy.allows(|| panic!()));
    }
    #[test]
    fn fullscreen_on_left_monitor_excludes_normal_maximize_and_desktop() {
        let screen = RECT {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        assert!(covers_monitor(screen, screen));
        assert!(covers_monitor(
            RECT {
                left: -1922,
                right: 3,
                ..screen
            },
            screen
        ));
        assert!(!covers_monitor(
            RECT {
                top: -168,
                ..screen
            },
            screen
        ));
        assert!(!covers_monitor(
            RECT {
                bottom: 840,
                ..screen
            },
            screen
        ));
        assert!(!covers_monitor(RECT::default(), screen));
        assert!(shell_window("WorkerW") && shell_window("Progman"));
        assert!(!shell_window("Chrome_WidgetWin_1"));
    }
}
