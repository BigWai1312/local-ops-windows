use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{Controls::*, Input::KeyboardAndMouse::GetFocus},
};
pub const EVENT: u32 = WM_APP + 1;
pub const ICON: u32 = WM_APP + 2;
pub const REOPEN: u32 = WM_APP + 4;
pub const REICON: u32 = WM_APP + 5;
pub const CLASS: &str = "LocalOpsLite.Window.v1";

use windows_sys::Win32::{
    Graphics::{Dwm::*, GdiPlus as gp},
    UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
};
const fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}
const BG: u32 = rgb(0xf2f8f8);
const RAIL: u32 = rgb(0xe5f4f2);
const INK: u32 = rgb(0x152f36);
const SUB: u32 = rgb(0x526b73);
const GREEN: u32 = rgb(0x006b54);
const MINT: u32 = rgb(0xccece4);
const BORDER: u32 = rgb(0xd9e7e6);
const SOFT: u32 = rgb(0xeff5f6);
const RED: u32 = rgb(0xb43343);
const WHITE: u32 = 0xffffff;

pub fn font(i: usize) -> HFONT {
    static F: OnceLock<[usize; 9]> = OnceLock::new();
    F.get_or_init(|| {
        [
            (-15, 400),
            (-16, 600),
            (-25, 700),
            (-13, 400),
            (-18, 400),
            (-21, 400),
            (-20, 650),
            (-14, 500),
            (-14, 400),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (n, b))| unsafe {
            let family = match i {
                4 | 5 => "Segoe MDL2 Assets",
                6 => "Segoe UI",
                7 => "Consolas",
                _ => "Microsoft YaHei UI",
            };
            CreateFontW(
                n,
                0,
                0,
                0,
                b,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                w(family).as_ptr(),
            ) as usize
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
    })[i] as _
}

pub fn rail(width: i32) -> i32 {
    if width < 960 {
        156
    } else {
        194
    }
}
fn rect(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

unsafe extern "system" fn hover(
    c: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    _: usize,
) -> isize {
    if msg == WM_MOUSEMOVE || msg == WM_MOUSELEAVE {
        let state = GetWindowLongPtrW(c, GWLP_USERDATA);
        let inside = msg == WM_MOUSEMOVE;
        if inside != (state & 2 != 0) {
            if inside {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                    dwFlags: TME_LEAVE,
                    hwndTrack: c,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
            }
            SetWindowLongPtrW(c, GWLP_USERDATA, (state & 1) | if inside { 2 } else { 0 });
            render(c);
        }
    }
    if msg == WM_SETCURSOR {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
        return 1;
    }
    DefSubclassProc(c, msg, wp, lp)
}
pub fn active(h: HWND, id: i32, on: bool) {
    unsafe {
        let c = child(h, id);
        let state = GetWindowLongPtrW(c, GWLP_USERDATA);
        if (state & 1 != 0) != on {
            SetWindowLongPtrW(c, GWLP_USERDATA, (state & 2) | on as isize);
            render(c);
        }
    }
}
pub fn child(h: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(h, id) }
}
pub fn value(h: HWND, id: i32) -> String {
    unsafe {
        let c = child(h, id);
        let mut b = vec![0; GetWindowTextLengthW(c) as usize + 1];
        let n = GetWindowTextW(c, b.as_mut_ptr(), b.len() as _);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
pub fn set(h: HWND, id: i32, s: &str) {
    unsafe {
        SetWindowTextW(child(h, id), w(s).as_ptr());
    }
}
pub fn position(h: HWND, id: i32, x: i32, y: i32, width: i32, height: i32) {
    unsafe {
        MoveWindow(child(h, id), x, y, width, height, 1);
    }
}
pub fn dimensions(h: HWND) -> (i32, i32) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        (r.right, r.bottom)
    }
}
pub fn render(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 1);
    }
}
pub fn make(h: HWND, id: i32, class: &str, text: &str, style: u32, weight: usize) -> Result<HWND> {
    unsafe {
        let c = CreateWindowExW(
            0,
            w(class).as_ptr(),
            w(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            1,
            1,
            h,
            id as _,
            null_mut(),
            null(),
        );
        jobs::check((!c.is_null()) as _)?;
        SendMessageW(c, WM_SETFONT, font(weight) as _, 1);
        Ok(c)
    }
}
pub fn button(h: HWND, id: i32, s: &str) -> Result<()> {
    let c = make(h, id, "BUTTON", s, WS_TABSTOP | BS_OWNERDRAW as u32, 0)?;
    unsafe {
        SetWindowSubclass(c, Some(hover), 1, 0);
    }
    Ok(())
}
pub fn input(h: HWND, id: i32, placeholder: &str, multi: bool) -> Result<HWND> {
    unsafe {
        let extra = if multi {
            WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32
        } else {
            ES_AUTOHSCROLL as u32
        };
        let c = make(h, id, "EDIT", "", WS_TABSTOP | extra, 0)?;
        SendMessageW(c, EM_SETMARGINS, 3, 1 | (1 << 16));
        SendMessageW(c, EM_SETCUEBANNER, 1, w(placeholder).as_ptr() as _);
        SendMessageW(c, EM_SETLIMITTEXT, if multi { 200000 } else { 32767 }, 0);
        Ok(c)
    }
}

unsafe fn fill(dc: HDC, r: RECT, color: u32, radius: i32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    if radius > 0 {
        static GDIP: OnceLock<usize> = OnceLock::new();
        let token = GDIP.get_or_init(|| {
            let mut t = 0;
            let input = gp::GdiplusStartupInput {
                GdiplusVersion: 1,
                SuppressExternalCodecs: 1,
                ..Default::default()
            };
            gp::GdiplusStartup(&mut t, &input, null_mut());
            t
        });
        let mut g = null_mut();
        if *token != 0 && gp::GdipCreateFromHDC(dc, &mut g) == 0 {
            gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
            let mut b = null_mut();
            let mut path = null_mut();
            let mut painted = false;
            if gp::GdipCreateSolidFill(0xff000000 | rgb(color), &mut b) == 0 {
                if gp::GdipCreatePath(gp::FillModeAlternate, &mut path) == 0 {
                    let d = (2 * radius)
                        .min(r.right - r.left - 1)
                        .min(r.bottom - r.top - 1);
                    let x = r.right - d - 1;
                    let y = r.bottom - d - 1;
                    for (a, b, angle) in [
                        (r.left, r.top, 180.),
                        (x, r.top, 270.),
                        (x, y, 0.),
                        (r.left, y, 90.),
                    ] {
                        gp::GdipAddPathArcI(path, a, b, d, d, angle, 90.);
                    }
                    gp::GdipClosePathFigure(path);
                    painted = gp::GdipFillPath(g, b as _, path) == 0;
                    gp::GdipDeletePath(path);
                }
                gp::GdipDeleteBrush(b as _);
            }
            gp::GdipDeleteGraphics(g);
            if painted {
                return;
            }
        }
    }
    SetDCBrushColor(dc, color);
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as _);
}
unsafe fn panel(dc: HDC, mut r: RECT, color: u32, line: u32, rad: i32) {
    fill(dc, r, line, rad);
    InflateRect(&mut r, -1, -1);
    fill(dc, r, color, rad - 1)
}
unsafe fn label(dc: HDC, s: &str, mut r: RECT, color: u32, f: usize, align: u32) {
    let old = SelectObject(dc, font(f));
    SetBkMode(dc, TRANSPARENT as _);
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut r,
        DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | align,
    );
    SelectObject(dc, old);
}
unsafe fn icon(dc: HDC, code: u32, x: i32, y: i32, color: u32, big: bool) {
    let s = char::from_u32(code).unwrap_or_default().to_string();
    label(
        dc,
        &s,
        rect(x - 14, y - 14, 28, 28),
        color,
        if big { 5 } else { 4 },
        DT_CENTER,
    );
}
unsafe fn measure(dc: HDC, s: &str, f: usize) -> i32 {
    let old = SelectObject(dc, font(f));
    let mut size = SIZE::default();
    let buf = w(s);
    GetTextExtentPoint32W(dc, buf.as_ptr(), (buf.len() - 1) as _, &mut size);
    SelectObject(dc, old);
    size.cx
}
unsafe fn field(h: HWND, id: i32) -> RECT {
    let mut r = RECT::default();
    GetWindowRect(child(h, id), &mut r);
    MapWindowPoints(null_mut(), h, &mut r as *mut _ as _, 2);
    r
}
unsafe fn background(h: HWND, dc: HDC) {
    let (width, height) = dimensions(h);
    let side = rail(width);
    let (x, end) = (side + 26, width - 26);
    let span = end - x;
    let page = GetWindowLongPtrW(h, GWLP_USERDATA);
    fill(dc, rect(0, 0, width, height), BG, 0);
    if page == 0 {
        return;
    }
    fill(dc, rect(0, 0, side, height), RAIL, 0);
    fill(dc, rect(side, 0, 1, height), BORDER, 0);
    let mark = GetClassLongPtrW(h, GCLP_HICON) as HICON;
    DrawIconEx(dc, 18, 23, mark, 36, 36, 0, null_mut(), DI_NORMAL);
    label(dc, "Local Ops", rect(61, 20, 94, 40), INK, 6, 0);
    if side > 160 {
        fill(dc, rect(154, 30, 31, 20), MINT, 6);
        label(dc, "Lite", rect(154, 29, 31, 21), GREEN, 3, DT_CENTER);
    }
    fill(dc, rect(16, height - 134, side - 32, 1), rgb(0xcce2df), 0);
    label(dc, &value(h, 5), rect(x, 19, span - 146, 44), INK, 2, 0);
    if page == 1 || page == 2 {
        let mut search = field(h, 6);
        search.left -= 36;
        search.right += 10;
        InflateRect(&mut search, 0, 10);
        panel(
            dc,
            search,
            WHITE,
            if GetFocus() == child(h, 6) {
                GREEN
            } else {
                rgb(0xcddedd)
            },
            11,
        );
        icon(dc, 0xe721, x + 21, search.top + 21, SUB, false);
        if SendMessageW(child(h, 7), LB_GETCOUNT, 0, 0) == 0 {
            icon(dc, 0xe721, x + span / 2, height / 2 - 20, GREEN, true);
            label(
                dc,
                &value(h, 9),
                rect(x, height / 2, span, 37),
                SUB,
                0,
                DT_CENTER,
            );
        }
    } else if page == 4 {
        panel(dc, rect(x, 82, span, height - 191), WHITE, BORDER, 17);
        for (id, title) in [(12, 70), (13, 71), (14, 72), (15, 73), (16, 74)] {
            let mut r = field(h, id);
            label(
                dc,
                &value(h, title),
                rect(x + 24, r.top - 2, 102, 25),
                SUB,
                8,
                0,
            );
            InflateRect(&mut r, 10, 10);
            panel(
                dc,
                r,
                WHITE,
                if GetFocus() == child(h, id) {
                    GREEN
                } else {
                    rgb(0xc9dbda)
                },
                10,
            );
        }
        let t = field(h, 44);
        label(dc, "类型", rect(t.left - 55, t.top, 50, 42), SUB, 8, 0);
    } else if page == 5 {
        panel(dc, rect(x, 82, span, height - 191), WHITE, BORDER, 16);
    } else {
        for (i, (title, glyph)) in [
            ("登录时启动", 0xe7e8),
            ("导入项目", 0xe8b5),
            ("数据目录", 0xe8b7),
            ("版本与更新", 0xe895),
        ]
        .iter()
        .enumerate()
        {
            let top = 82 + i as i32 * 100;
            panel(dc, rect(x, top, span, 88), WHITE, BORDER, 14);
            fill(dc, rect(x + 18, top + 23, 42, 42), rgb(0xe4f6f1), 12);
            icon(dc, *glyph, x + 39, top + 44, GREEN, true);
            label(dc, title, rect(x + 76, top + 15, span - 248, 28), INK, 1, 0);
            label(
                dc,
                &value(h, 77 + i as i32),
                rect(x + 76, top + 44, span - 246, 25),
                SUB,
                3,
                0,
            );
        }
        label(
            dc,
            "关闭窗口后继续在托盘运行。退出程序将结束 Lite 启动的项目。",
            rect(x, 490, span, 32),
            SUB,
            3,
            0,
        );
    }
    if page != 3 {
        let top = height - 90;
        fill(dc, rect(x, top + 3, span, 68), rgb(0xe1eceb), 17);
        panel(dc, rect(x, top, span, 68), WHITE, BORDER, 17);
        let first = match page {
            1 => 20,
            2 => 30,
            4 => 41,
            _ => 61,
        };
        let left = field(h, first).left;
        if left - x > 80 {
            let text = value(h, 9);
            if !text.is_empty() {
                label(
                    dc,
                    &text,
                    rect(x + 19, top + 12, left - x - 37, 44),
                    SUB,
                    8,
                    0,
                );
                fill(dc, rect(left - 10, top + 21, 1, 26), BORDER, 0);
            }
        }
    }
}
unsafe fn project_icon(dc: HDC, id: &str, mid: i32) -> bool {
    static ICONS: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    let icons = ICONS.get_or_init(|| {
        let Ok(exe) = std::env::current_exe() else {
            return HashMap::new();
        };
        let Ok(files) = fs::read_dir(exe.with_file_name("data").join("icons")) else {
            return HashMap::new();
        };
        files
            .flatten()
            .filter_map(|entry| {
                let p = entry.path();
                let key = p.file_stem()?.to_str()?;
                if key.len() != 16
                    || !key.bytes().all(|b| b.is_ascii_hexdigit())
                    || p.extension()? != "png"
                    || !entry.file_type().ok()?.is_file()
                    || entry.metadata().ok()?.len() > 1024 * 1024
                {
                    return None;
                }
                Some((key.to_owned(), p))
            })
            .collect()
    });
    let Some(path) = icons.get(id) else {
        return false;
    };
    let mut image = null_mut();
    if gp::GdipLoadImageFromFile(w(&path.to_string_lossy()).as_ptr(), &mut image) != 0 {
        return false;
    }
    let mut g = null_mut();
    let mut ok = false;
    if gp::GdipCreateFromHDC(dc, &mut g) == 0 {
        ok = gp::GdipDrawImageRectI(g, image, 22, mid - 15, 30, 30) == 0;
        gp::GdipDeleteGraphics(g);
    }
    gp::GdipDisposeImage(image);
    ok
}
unsafe fn draw(h: HWND, d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let r = d.rcItem;
    let selected = d.itemState & ODS_SELECTED != 0;
    let mid = (r.top + r.bottom) / 2;
    if d.CtlType == ODT_LISTBOX {
        fill(dc, r, BG, 0);
        if d.itemID == u32::MAX {
            return;
        }
        let n = SendMessageW(d.hwndItem, LB_GETTEXTLEN, d.itemID as _, 0);
        if n < 0 {
            return;
        }
        let mut buf = vec![0u16; n as usize + 1];
        SendMessageW(d.hwndItem, LB_GETTEXT, d.itemID as _, buf.as_mut_ptr() as _);
        let text = String::from_utf16_lossy(&buf[..n as usize]);
        let mut cells = text.split('\t');
        let name = cells.next().unwrap_or("");
        let desc = cells.next().unwrap_or("");
        let right = cells.next().unwrap_or("");
        let status = cells.next().unwrap_or("");
        let monitor = GetWindowLongPtrW(h, GWLP_USERDATA) == 2;
        let active = matches!(status, "运行中" | "监听中" | "已完成");
        let warning = status.contains("占用") || status.contains("异常");
        let (ink, pill) = if active {
            (GREEN, rgb(0xdef6eb))
        } else if warning {
            (rgb(0x97550b), rgb(0xffefd6))
        } else {
            (SUB, rgb(0xeff3f5))
        };
        let card = rect(1, r.top + 4, r.right - 3, r.bottom - r.top - 8);
        panel(
            dc,
            card,
            if selected { rgb(0xf7fffc) } else { WHITE },
            if selected { rgb(0x44ab91) } else { BORDER },
            13,
        );
        if selected {
            fill(dc, rect(2, mid - 13, 4, 26), GREEN, 2);
        }
        let hash = name.chars().fold(0, |a, c| (a + c as usize) % 6);
        let (tint, accent, mut glyph) = [
            (0xe1f5ec, 0x00785b, 0xe774),
            (0xe8efff, 0x4166bd, 0xe8a1),
            (0xf1ebff, 0x7751b5, 0xe943),
            (0xffefdd, 0xb36723, 0xe756),
            (0xdff3f8, 0x0c7289, 0xe7f4),
            (0xfbe8ef, 0xac4765, 0xe8b7),
        ][hash];
        if right.starts_with("任务") {
            glyph = 0xe9d9
        }
        fill(dc, rect(17, mid - 20, 40, 40), rgb(tint), 11);
        if !cells.next().is_some_and(|id| project_icon(dc, id, mid)) {
            icon(dc, glyph, 37, mid, rgb(accent), true);
        }
        let badge_width = (measure(dc, status, 3) + 34).max(82);
        let edge = r.right - badge_width - 19;
        let left = 71;
        let right_edge = if monitor { edge - 180 } else { edge - 17 };
        let meta = right
            .trim_start_matches("服务")
            .trim_start_matches("任务")
            .trim();
        let has_meta = !meta.is_empty() || right.starts_with("任务");
        let meta = if right.starts_with("任务") {
            right
        } else {
            meta
        };
        let tag_width = if has_meta {
            measure(
                dc,
                meta,
                if monitor || meta.starts_with(':') {
                    7
                } else {
                    3
                },
            ) + 20
        } else {
            0
        };
        let room = right_edge - left - tag_width - 14;
        label(dc, name, rect(left, mid - 25, room, 26), INK, 1, 0);
        if has_meta {
            let start = left + measure(dc, name, 1).min(room) + 12;
            fill(dc, rect(start, mid - 22, tag_width, 21), rgb(0xe7f1f3), 6);
            label(
                dc,
                meta,
                rect(start, mid - 23, tag_width, 23),
                rgb(0x345b66),
                if monitor || meta.starts_with(':') {
                    7
                } else {
                    3
                },
                DT_CENTER,
            );
        }
        let mut metrics = desc.split('|');
        label(
            dc,
            metrics.next().unwrap_or_default(),
            rect(left, mid + 1, right_edge - left, 24),
            SUB,
            3,
            0,
        );
        if monitor {
            for (index, caption) in ["CPU", "内存"].iter().enumerate() {
                let start = edge - 174 + (index as i32) * 84;
                label(dc, caption, rect(start, mid - 23, 79, 22), SUB, 3, 0);
                label(
                    dc,
                    metrics.next().unwrap_or("—"),
                    rect(start, mid, 81, 24),
                    INK,
                    8,
                    0,
                );
            }
        }
        fill(dc, rect(edge, mid - 14, badge_width, 28), pill, 14);
        fill(dc, rect(edge + 12, mid - 3, 7, 7), ink, 4);
        label(
            dc,
            status,
            rect(edge + 25, mid - 14, badge_width - 29, 28),
            ink,
            3,
            0,
        );
        return;
    }
    let id = d.CtlID as i32;
    let state = GetWindowLongPtrW(d.hwndItem, GWLP_USERDATA);
    let active = state & 1 != 0;
    let hot = state & 2 != 0;
    let disabled = d.itemState & ODS_DISABLED != 0;
    let nav = matches!(id, 1..=3 | 55 | 90);
    let filter = matches!(id, 81..=83);
    let primary = matches!(id, 10 | 20 | 40);
    let danger = matches!(id, 21 | 25 | 32 | 55);
    let bg = if nav {
        RAIL
    } else if matches!(id, 10 | 11 | 81..=83) {
        BG
    } else {
        WHITE
    };
    let mut color = if danger {
        RED
    } else if nav {
        SUB
    } else {
        INK
    };
    fill(dc, r, bg, 0);
    if disabled {
        color = rgb(0x99aaab)
    } else if primary {
        fill(
            dc,
            r,
            if selected {
                rgb(0x004934)
            } else if hot {
                rgb(0x008669)
            } else {
                GREEN
            },
            10,
        );
        color = WHITE;
    } else if active {
        fill(dc, r, if nav { MINT } else { rgb(0xd8eee9) }, 10);
        color = GREEN;
        if nav {
            fill(dc, rect(1, mid - 11, 4, 22), GREEN, 2);
        }
    } else if selected || hot {
        fill(
            dc,
            r,
            if danger { rgb(0xffe9ea) } else { rgb(0xdff0ef) },
            10,
        );
    } else if matches!(id,11|42..=44|50..=53) {
        panel(dc, r, SOFT, BORDER, 10);
        color = GREEN;
    }
    let glyph = match id {
        1 => 0xe80f,
        2 => 0xe9d9,
        3 => 0xe713,
        55 => 0xe7e8,
        90 => 0xe896,
        10 | 31 => 0xe710,
        11 | 22 | 62 => 0xe72c,
        20 => 0xe768,
        21 | 32 => 0xe71a,
        23 => 0xe8a5,
        24 => 0xe70f,
        25 => 0xe74d,
        26 | 30 | 53 => 0xe8a7,
        40 => 0xe74e,
        41 => 0xe8bb,
        42 | 52 => 0xe8b7,
        43 | 63 => 0xe8a5,
        44 => 0xe8ab,
        50 => 0xe8b5,
        61 => 0xe72b,
        _ => 0,
    };
    let text = value(h, id);
    let f = if filter { 8 } else { 0 };
    let space = if glyph == 0 { 0 } else { 24 };
    let start = if nav {
        18
    } else {
        ((r.right - measure(dc, &text, f) - space) / 2).max(3)
    };
    if glyph != 0 {
        icon(dc, glyph, start + 9, mid, color, false);
    }
    let x = start + space + if nav { 8 } else { 0 };
    label(
        dc,
        &text,
        rect(x, r.top, r.right - x, r.bottom - r.top),
        color,
        f,
        0,
    );
    if d.itemState & ODS_FOCUS != 0
        && GetFocus() == d.hwndItem
        && SendMessageW(d.hwndItem, WM_QUERYUISTATE, 0, 0) & 1 == 0
    {
        let mut inner = r;
        InflateRect(&mut inner, -4, -4);
        DrawFocusRect(dc, &inner);
    }
}
pub unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    static TASKBAR: OnceLock<u32> = OnceLock::new();
    if msg >= 0xc000
        && msg == *TASKBAR.get_or_init(|| RegisterWindowMessageW(w("TaskbarCreated").as_ptr()))
    {
        PostMessageW(h, REICON, 0, 0);
        return 0;
    }
    match msg {
        // Explorer may deliver the callback directly, bypassing GetMessage.
        ICON if wp == 1 => {
            match lp as u32 & 0xffff {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT | 1025 | NIN_BALLOONUSERCLICK => {
                    PostMessageW(h, EVENT, 93, 0);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    PostMessageW(h, EVENT, 95, 0);
                }
                _ => {}
            }
            0
        }
        WM_ERASEBKGND => {
            background(h, wp as _);
            1
        }
        WM_GETMINMAXINFO => {
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 840, y: 640 };
            0
        }
        WM_MEASUREITEM => {
            (*(lp as *mut MEASUREITEMSTRUCT)).itemHeight = 64;
            1
        }
        WM_DRAWITEM => {
            draw(h, &*(lp as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = wp as HDC;
            SetTextColor(dc, INK);
            let bg = if msg == WM_CTLCOLORLISTBOX { BG } else { WHITE };
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            GetStockObject(DC_BRUSH) as _
        }
        WM_CLOSE => {
            PostMessageW(h, EVENT, 90, 0);
            0
        }
        WM_SIZE => {
            PostMessageW(
                h,
                EVENT,
                if wp == SIZE_MINIMIZED as usize {
                    90
                } else {
                    91
                },
                0,
            );
            0
        }
        WM_COMMAND => {
            let id = wp & 65535;
            let code = wp >> 16;
            if code == EN_SETFOCUS as usize || code == EN_KILLFOCUS as usize {
                render(h);
            }
            if code == 0
                || (id == 6 && code == EN_CHANGE as usize)
                || (id == 7 && code == LBN_SELCHANGE as usize)
            {
                PostMessageW(h, EVENT, id, 0);
            }
            0
        }
        WM_TIMER if wp == 2 => {
            PostMessageW(h, EVENT, 94, 0);
            0
        }
        WM_TIMER => {
            PostMessageW(h, EVENT, 92, 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
pub fn window() -> Result<HWND> {
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        let name = w(CLASS);
        let wc = WNDCLASSW {
            hInstance: module,
            lpszClassName: name.as_ptr(),
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(module, 1 as _),
            hbrBackground: CreateSolidBrush(BG),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let h = CreateWindowExW(
            0,
            name.as_ptr(),
            w(TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1120,
            780,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        jobs::check((!h.is_null()) as _)?;
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR as _, &BG as *const _ as _, 4);
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            &DWMWCP_ROUND as *const _ as _,
            4,
        );
        Ok(h)
    }
}
