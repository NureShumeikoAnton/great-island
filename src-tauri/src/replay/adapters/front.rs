//! The window in front, when it fills its monitor: which program it is and its title.

use crate::{program, replay::front::Front};
use windows::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId,
    },
};

/// The desktop's own windows fill the monitor too.
const DESKTOP: &[&str] = &["Progman", "WorkerW"];

/// `None` — nothing in front, the desktop, or a window smaller than its monitor.
pub fn fullscreen() -> Option<Front> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return None;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, &mut class);
        let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
        if DESKTOP.contains(&class.as_str()) {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(window, &mut rect).ok()?;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let screen = info.rcMonitor;
        let fills = rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom;
        if !fills {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let exe = program::path(pid)?;
        let mut title = [0u16; 256];
        let len = GetWindowTextW(window, &mut title);
        Some(Front {
            description: program::description(&exe),
            exe,
            title: String::from_utf16_lossy(&title[..len.max(0) as usize]),
        })
    }
}
