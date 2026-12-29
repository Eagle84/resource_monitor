use crate::win::*;
use std::ptr::null;

/// Shell surfaces that can fill the monitor without being a fullscreen app.
const SHELL_CLASSES: [&str; 5] =
    ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"];

const GW_HWNDPREV: u32 = 3;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TOPMOST: i32 = 0x8;
const MAXIMIZED_WITH_CAPTION: i32 = 0x01C0_0000;

/// Taskbars on extra monitors do not expose where their clock starts, so leave it this much room (96-dpi pixels).
const SECONDARY_CLOCK: f32 = 100.0;

pub struct Place {
    pub scale: f32,
    pub top: i32,
    pub height: i32,
    /// Where the notification area starts, which is where the strip ends.
    pub right: i32,
}

/// The taskbar of every monitor.
pub fn all() -> Vec<Handle> {
    let mut taskbars = Vec::new();
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let class = wide(class);
        let next = |after| match unsafe { FindWindowExW(0, after, class.as_ptr(), null()) } {
            0 => None,
            found => Some(found),
        };
        taskbars.extend(std::iter::successors(next(0), |&found| next(found)));
    }
    taskbars
}

/// Finds where the strip belongs on a taskbar, or None when it should not be shown there.
pub fn locate(taskbar: Handle) -> Option<Place> {
    unsafe {
        if IsWindowVisible(taskbar) == 0 {
            return None;
        }

        // The shell drops the taskbar out of the topmost band while a fullscreen app covers it,
        // even when the focus is on another monitor.
        if GetWindowLongW(taskbar, GWL_EXSTYLE) & WS_EX_TOPMOST == 0 {
            return None;
        }

        let bar = bounds(taskbar);
        let height = bar.bottom - bar.top;
        let monitor = monitor_of(taskbar);
        let on_screen = bar.bottom.min(monitor.bottom) - bar.top.max(monitor.top);
        if on_screen < height / 2 || fullscreen_app_on(&monitor) {
            return None;
        }

        let tray = FindWindowExW(taskbar, 0, wide("TrayNotifyWnd").as_ptr(), null());
        let scale = GetDpiForWindow(taskbar) as f32 / 96.0;
        Some(Place {
            scale,
            top: bar.top,
            height,
            right: if tray == 0 { bar.right - (SECONDARY_CLOCK * scale) as i32 } else { bounds(tray).left },
        })
    }
}

pub fn is_above(taskbar: Handle, window: Handle) -> bool {
    let above = |w: &Handle| match unsafe { GetWindow(*w, GW_HWNDPREV) } {
        0 => None,
        next => Some(next),
    };
    std::iter::successors(Some(window), above).any(|w| w == taskbar)
}

fn fullscreen_app_on(monitor: &Rect) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window == 0 {
            return false;
        }
        let area = bounds(window);
        if area.left > monitor.left || area.top > monitor.top || area.right < monitor.right || area.bottom < monitor.bottom {
            return false;
        }
        // With an auto-hidden taskbar an ordinary maximized window also covers the monitor.
        if GetWindowLongW(window, GWL_STYLE) & MAXIMIZED_WITH_CAPTION == MAXIMIZED_WITH_CAPTION {
            return false;
        }
        let mut name = [0u16; 64];
        let length = GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) as usize;
        !SHELL_CLASSES.contains(&String::from_utf16_lossy(&name[..length]).as_str())
    }
}

fn bounds(window: Handle) -> Rect {
    let mut rect = Rect::default();
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

fn monitor_of(window: Handle) -> Rect {
    const NEAREST: u32 = 2;
    let mut info = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: Rect::default(), work: Rect::default(), flags: 0 };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, NEAREST), &mut info) };
    info.monitor
}
