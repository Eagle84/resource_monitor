//! The user32, gdi32 and advapi32 declarations shared by the window code.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type Handle = isize;
pub type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
pub type TimerProc = unsafe extern "system" fn(Handle, u32, usize, u32);
pub type WinEventProc = unsafe extern "system" fn(Handle, u32, Handle, i32, i32, u32, u32);

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Pair {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct WndClass {
    pub style: u32,
    pub proc: WndProc,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub name: *const u16,
}

#[repr(C)]
pub struct Msg {
    pub window: Handle,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub point: Pair,
}

#[repr(C)]
pub struct MonitorInfo {
    pub size: u32,
    pub monitor: Rect,
    pub work: Rect,
    pub flags: u32,
}

#[repr(C)]
pub struct Blend {
    pub op: u8,
    pub flags: u8,
    pub alpha: u8,
    pub format: u8,
}

/// BITMAPINFOHEADER
#[repr(C)]
pub struct BitmapHeader {
    pub size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bits: u16,
    pub rest: [u32; 6],
}

#[link(name = "user32")]
extern "system" {
    pub fn SetProcessDpiAwarenessContext(context: Handle) -> i32;
    pub fn RegisterClassW(class: *const WndClass) -> u16;
    pub fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, width: i32, height: i32, parent: Handle, menu: Handle, instance: Handle, param: *const c_void) -> Handle;
    pub fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    pub fn DestroyWindow(window: Handle) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn GetMessageW(message: *mut Msg, window: Handle, min: u32, max: u32) -> i32;
    pub fn DispatchMessageW(message: *const Msg) -> isize;
    pub fn SetCoalescableTimer(window: Handle, id: usize, interval: u32, callback: Option<TimerProc>, tolerance: u32) -> usize;
    pub fn SetWinEventHook(min: u32, max: u32, module: Handle, callback: WinEventProc, process: u32, thread: u32, flags: u32) -> Handle;
    pub fn LoadCursorW(instance: Handle, name: usize) -> Handle;
    pub fn ShowWindow(window: Handle, command: i32) -> i32;
    pub fn SetWindowPos(window: Handle, after: Handle, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    pub fn SetForegroundWindow(window: Handle) -> i32;
    pub fn GetForegroundWindow() -> Handle;
    pub fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16) -> Handle;
    pub fn GetClassNameW(window: Handle, name: *mut u16, size: i32) -> i32;
    pub fn GetWindow(window: Handle, direction: u32) -> Handle;
    pub fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
    pub fn GetWindowLongW(window: Handle, index: i32) -> i32;
    pub fn IsWindowVisible(window: Handle) -> i32;
    pub fn GetDpiForWindow(window: Handle) -> u32;
    pub fn MonitorFromWindow(window: Handle, flags: u32) -> Handle;
    pub fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
    pub fn GetCursorPos(point: *mut Pair) -> i32;
    pub fn CreatePopupMenu() -> Handle;
    pub fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, reserved: i32, window: Handle, rect: *const Rect) -> i32;
    pub fn DestroyMenu(menu: Handle) -> i32;
    pub fn UpdateLayeredWindow(window: Handle, screen: Handle, position: *const Pair, size: *const Pair, source: Handle, source_position: *const Pair, key: u32, blend: *const Blend, flags: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub fn DeleteDC(dc: Handle) -> i32;
    pub fn CreateDIBSection(dc: Handle, info: *const BitmapHeader, usage: u32, bits: *mut *mut u32, section: Handle, offset: u32) -> Handle;
    pub fn SelectObject(dc: Handle, object: Handle) -> Handle;
    pub fn DeleteObject(object: Handle) -> i32;
    pub fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strikeout: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch: u32, face: *const u16) -> Handle;
    pub fn SetTextColor(dc: Handle, color: u32) -> u32;
    pub fn SetBkMode(dc: Handle, mode: i32) -> i32;
    pub fn GetTextExtentPoint32W(dc: Handle, text: *const u16, length: i32, size: *mut Pair) -> i32;
    pub fn TextOutW(dc: Handle, x: i32, y: i32, text: *const u16, length: i32) -> i32;
    pub fn GdiFlush() -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(key: isize, path: *const u16, name: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    pub fn RegSetKeyValueW(key: isize, path: *const u16, name: *const u16, kind: u32, data: *const c_void, size: u32) -> i32;
    pub fn RegDeleteKeyValueW(key: isize, path: *const u16, name: *const u16) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(security: *const c_void, owner: i32, name: *const u16) -> Handle;
    pub fn GetLastError() -> u32;
}

#[link(name = "imm32")]
extern "system" {
    pub fn ImmDisableIME(thread: u32) -> i32;
}
