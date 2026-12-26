#![windows_subsystem = "windows"]
use std::{
    collections::HashMap,
    fs,
    mem::{size_of, size_of_val},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
mod jobs;
mod ports;
mod store;
mod ui;
mod update;
use store::Project;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const DONE: u32 = WM_APP + 3;
const TITLE: &str = "本地运维台 · Lite";
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn confirm(h: HWND, s: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            w(s).as_ptr(),
            w(TITLE).as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
fn alert(h: HWND, s: &str) {
    unsafe {
        MessageBoxW(
            h,
            w(s).as_ptr(),
            w(TITLE).as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
fn shell(h: HWND, verb: &str, path: &str, args: &str) -> Result<()> {
    if unsafe {
        ShellExecuteW(
            h,
            w(verb).as_ptr(),
            w(path).as_ptr(),
            w(args).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize
        <= 32
    {
        return Err("Windows 未能打开目标，或用户取消了操作。".into());
    }
    Ok(())
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 5 && args[1] == "--resolve" {
        return ports::force(
            null_mut(),
            args[2].parse()?,
            args[3].parse()?,
            args[4].parse()?,
            true,
        );
    }
    let base = std::env::current_exe()?.parent().unwrap().to_path_buf();
    ui::run(base, args.get(1).is_some_and(|a| a == "--background"))
}
fn main() {
    if let Err(e) = run() {
        alert(null_mut(), &e.to_string())
    }
}
mod desktop;
#[cfg(test)]
mod tests;
mod view;
