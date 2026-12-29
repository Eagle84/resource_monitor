#![windows_subsystem = "windows"]

mod canvas;
mod metrics;
mod startup;
mod taskbar;
mod win;

use canvas::Canvas;
use metrics::{Metrics, Reading};
use std::cell::RefCell;
use std::ptr::null;
use std::time::Duration;
use taskbar::Place;
use win::*;

const APP_NAME: &str = "ResourceStrip";
const REFRESH_MS: u32 = 1000;
/// Rates over a shorter span than this are mostly noise.
const MIN_SPAN: Duration = Duration::from_millis(500);

/// The strip on one taskbar.
struct Strip {
    taskbar: Handle,
    window: Handle,
    canvas: Option<Canvas>,
    position: Pair,
    shown: bool,
}

struct App {
    metrics: Metrics,
    reading: Reading,
    strips: Vec<Strip>,
    light: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

impl App {
    /// Follows the taskbars; takes a new reading when `refresh` is set or a strip reappears.
    fn update(&mut self, refresh: bool) {
        let taskbars = taskbar::all();
        self.strips.retain(|s| taskbars.contains(&s.taskbar));
        for taskbar in taskbars {
            if !self.strips.iter().any(|s| s.taskbar == taskbar) {
                self.strips.push(Strip::new(taskbar));
            }
        }

        let places: Vec<_> = self.strips.iter().map(|s| taskbar::locate(s.taskbar)).collect();
        let wanted = self.strips.iter().zip(&places).any(|(s, place)| place.is_some() && (refresh || !s.shown));
        if wanted && self.metrics.age() >= MIN_SPAN {
            self.reading = self.metrics.sample();
        }

        for (strip, place) in self.strips.iter_mut().zip(places) {
            match place {
                Some(place) => strip.show(&place, &self.reading, self.light),
                None => strip.hide(),
            }
        }
    }
}

impl Strip {
    fn new(taskbar: Handle) -> Self {
        let name = wide(APP_NAME);
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                name.as_ptr(), name.as_ptr(), WS_POPUP, 0, 0, 0, 0, 0, 0, 0, null(),
            )
        };
        Strip { taskbar, window, canvas: None, position: Pair::default(), shown: false }
    }

    fn show(&mut self, place: &Place, reading: &Reading, light: bool) {
        if !self.canvas.as_ref().is_some_and(|c| c.fits(place.scale, place.height)) {
            self.canvas = Some(Canvas::new(place.scale, place.height));
        }
        let canvas = self.canvas.as_mut().unwrap();
        let position = Pair { x: place.right - canvas.size.x, y: place.top };
        if canvas.draw(reading, light) || position != self.position {
            self.position = position;
            canvas.present(self.window, position);
        }

        unsafe {
            if !self.shown {
                self.shown = true;
                ShowWindow(self.window, SW_SHOWNOACTIVATE);
            }
            if taskbar::is_above(self.taskbar, self.window) {
                SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
            }
        }
    }

    fn hide(&mut self) {
        if self.shown {
            self.shown = false;
            unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.window) };
    }
}

/// Window calls can re-enter the window procedure; a nested update is simply dropped.
fn with_app(action: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        if let Ok(mut app) = cell.try_borrow_mut() {
            if let Some(app) = app.as_mut() {
                action(app);
            }
        }
    });
}

unsafe extern "system" fn window_proc(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
    match message {
        WM_SETTINGCHANGE => with_app(|app| {
            let light = startup::light_theme();
            if light != app.light {
                app.light = light;
                for canvas in app.strips.iter_mut().filter_map(|s| s.canvas.as_mut()) {
                    canvas.invalidate();
                }
                app.update(false);
            }
        }),
        WM_RBUTTONUP => show_menu(window),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

/// Clicking the taskbar raises it over the strip; react at once instead of on the next tick.
unsafe extern "system" fn on_foreground(_: Handle, _: u32, _: Handle, _: i32, _: i32, _: u32, _: u32) {
    with_app(|app| app.update(false));
}

unsafe extern "system" fn on_timer(_: Handle, _: u32, _: usize, _: u32) {
    with_app(|app| app.update(true));
}

unsafe fn show_menu(window: Handle) {
    const TOGGLE_STARTUP: usize = 1;
    const EXIT: usize = 2;

    let enabled = startup::is_enabled();
    let menu = CreatePopupMenu();
    AppendMenuW(menu, if enabled { MF_CHECKED } else { 0 }, TOGGLE_STARTUP, wide("Start with Windows").as_ptr());
    AppendMenuW(menu, 0, EXIT, wide("Exit").as_ptr());

    let mut cursor = Pair::default();
    GetCursorPos(&mut cursor);
    SetForegroundWindow(window); // otherwise the menu stays open when the user clicks elsewhere
    let choice = TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_RETURNCMD, cursor.x, cursor.y, 0, window, null());
    DestroyMenu(menu);

    match choice as usize {
        TOGGLE_STARTUP => startup::set_enabled(!enabled),
        EXIT => PostQuitMessage(0),
        _ => {}
    }
}

fn main() {
    unsafe {
        CreateMutexW(null(), 1, wide("ResourceStrip.SingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2);
        ImmDisableIME(u32::MAX); // no text input here, so keep the input-method DLLs out

        let name = wide(APP_NAME);
        RegisterClassW(&WndClass {
            style: 0,
            proc: window_proc,
            class_extra: 0,
            window_extra: 0,
            instance: 0,
            icon: 0,
            cursor: LoadCursorW(0, IDC_ARROW),
            background: 0,
            menu: null(),
            name: name.as_ptr(),
        });

        APP.set(Some(App {
            metrics: Metrics::new(),
            reading: Reading::default(),
            strips: Vec::new(),
            light: startup::light_theme(),
        }));
        with_app(|app| app.update(false));

        SetCoalescableTimer(0, 0, REFRESH_MS, Some(on_timer), 100);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0, on_foreground, 0, 0, 0);

        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

const PER_MONITOR_AWARE_V2: Handle = -4;
const HWND_TOPMOST: Handle = -1;
const IDC_ARROW: usize = 32512;
const ERROR_ALREADY_EXISTS: u32 = 183;
const EVENT_SYSTEM_FOREGROUND: u32 = 3;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOSIZE: u32 = 0x1;
const SWP_NOMOVE: u32 = 0x2;
const SWP_NOACTIVATE: u32 = 0x10;
const MF_CHECKED: u32 = 0x8;
const TPM_BOTTOMALIGN: u32 = 0x20;
const TPM_RETURNCMD: u32 = 0x100;
const WM_SETTINGCHANGE: u32 = 0x1A;
const WM_RBUTTONUP: u32 = 0x205;
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x8;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_LAYERED: u32 = 0x8_0000;
const WS_EX_NOACTIVATE: u32 = 0x800_0000;
