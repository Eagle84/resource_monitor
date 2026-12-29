//! Per-user registry settings: the "Start with Windows" entry and the taskbar theme.
use crate::win::*;
use std::ptr::null_mut;

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const APP_NAME: &str = "ResourceStrip";

const REG_SZ: u32 = 1;
const ALLOW_SZ: u32 = 2;
const ALLOW_DWORD: u32 = 0x10;

pub fn is_enabled() -> bool {
    let expected = command();
    let mut value = vec![0u16; expected.len()];
    let mut size = (value.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(APP_NAME).as_ptr(), ALLOW_SZ, null_mut(), value.as_mut_ptr().cast(), &mut size)
    };
    status == 0 && value == expected
}

pub fn set_enabled(enabled: bool) {
    let (key, name, value) = (wide(RUN_KEY), wide(APP_NAME), command());
    unsafe {
        if enabled {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), (value.len() * 2) as u32);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
}

pub fn light_theme() -> bool {
    let mut value = 0u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide(THEME_KEY).as_ptr(), wide("SystemUsesLightTheme").as_ptr(), ALLOW_DWORD, null_mut(), (&raw mut value).cast(), &mut size)
    };
    value == 1
}

fn command() -> Vec<u16> {
    let exe = std::env::current_exe().unwrap_or_default();
    wide(&format!("\"{}\"", exe.display()))
}
