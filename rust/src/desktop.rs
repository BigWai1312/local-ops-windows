use super::*;
use view::ICON;
use windows_sys::Win32::{System::Registry::*, UI::Controls::Dialogs::*};
pub fn tray(h: HWND, action: u32, tip: &str) -> bool {
    unsafe {
        let mut d = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uCallbackMessage: ICON,
            hIcon: GetClassLongPtrW(h, GCLP_HICON) as _,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            ..Default::default()
        };
        for (a, b) in d.szTip.iter_mut().zip(TITLE.encode_utf16()) {
            *a = b
        }
        if !tip.is_empty() {
            d.uFlags = NIF_INFO;
            for (a, b) in d.szInfoTitle.iter_mut().zip(TITLE.encode_utf16()) {
                *a = b
            }
            for (a, b) in d.szInfo.iter_mut().zip(tip.encode_utf16().take(254)) {
                *a = b
            }
        }
        Shell_NotifyIconW(action, &d) != 0
    }
}
pub fn popup(h: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, 93, w("显示本地运维台").as_ptr());
        AppendMenuW(menu, MF_STRING, 53, w("检查更新").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 55, w("退出程序").as_ptr());
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(h);
        let choice = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(h, WM_NULL, 0, 0);
        if choice > 0 {
            PostMessageW(h, view::EVENT, choice as _, 0);
        }
    }
}
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "LocalOpsLite";
pub fn startup() -> bool {
    unsafe {
        let mut n = 0;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w(KEY).as_ptr(),
            w(NAME).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut n,
        ) == 0
    }
}
pub fn toggle() -> Result<()> {
    unsafe {
        let result = if startup() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, w(KEY).as_ptr(), w(NAME).as_ptr())
        } else {
            let v = w(&format!(
                "\"{}\" --background",
                std::env::current_exe()?.display()
            ));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w(KEY).as_ptr(),
                w(NAME).as_ptr(),
                REG_SZ,
                v.as_ptr() as _,
                (v.len() * 2) as _,
            )
        };
        if result != 0 {
            return Err(std::io::Error::from_raw_os_error(result as _).into());
        }
        Ok(())
    }
}
pub fn browse(h: HWND, folder: bool, config: bool) -> Option<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 32768];
        if folder {
            let title = w("选择项目工作目录");
            let info = BROWSEINFOW {
                hwndOwner: h,
                ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                lpszTitle: title.as_ptr(),
                ..Default::default()
            };
            let pidl = SHBrowseForFolderW(&info);
            if pidl.is_null() {
                return None;
            }
            let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
            windows_sys::Win32::System::Com::CoTaskMemFree(pidl as _);
            if ok == 0 {
                return None;
            }
        } else {
            let filter = w(if config {
                "项目配置\0*.json\0"
            } else {
                "脚本\0*.cmd;*.bat;*.ps1;*.py;*.js;*.exe\0"
            });
            let mut dialog = OPENFILENAMEW {
                lStructSize: size_of::<OPENFILENAMEW>() as _,
                hwndOwner: h,
                lpstrFilter: filter.as_ptr(),
                lpstrFile: buf.as_mut_ptr(),
                nMaxFile: buf.len() as _,
                Flags: OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
                ..Default::default()
            };
            if GetOpenFileNameW(&mut dialog) == 0 {
                return None;
            }
        }
        Some(PathBuf::from(
            String::from_utf16(&buf[..buf.iter().position(|c| *c == 0)?]).ok()?,
        ))
    }
}
