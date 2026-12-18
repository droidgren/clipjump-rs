//! The preview of a History entry: its whole text, with a Find box, or the
//! stored image, fitted to the window. Copy puts it on the clipboard.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, CreateFontW,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteObject, FF_MODERN, FIXED_PITCH, FW_NORMAL, FillRect, GetSysColorBrush,
    HALFTONE, HFONT, OUT_DEFAULT_PRECIS, SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_GETSEL, EM_SCROLLCARET, EM_SETLIMITTEXT, EM_SETSEL};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GWLP_USERDATA, GetWindowLongPtrW, IDCANCEL, IDOK, MB_ICONERROR, MB_ICONINFORMATION,
    MB_OK, SW_HIDE, SendMessageW, SetWindowLongPtrW, SetWindowTextW, ShowWindow, WM_COMMAND, WM_DRAWITEM,
    WM_GETMINMAXINFO, WM_INITDIALOG, WM_SETFONT, WM_SIZE,
};
use windows::core::PCWSTR;

use crate::dlg::{self, GROW_X, GROW_Y, Layout, MOVE_X, MOVE_Y};
use crate::history_dlg::{Handler, Request};
use crate::imaging::{self, Pixels};
use crate::model::Kind;
use crate::res::{self, *};
use crate::store::Payload;
use crate::wide::to_wide;
use crate::{capture, foreground, strings};

struct Ctx<'a, 'h> {
    payload: &'a Payload,
    /// The text shown, as the edit control holds it (CRLF line ends).
    text: Option<Vec<u16>>,
    /// The image, over white.
    image: Option<Pixels>,
    title: String,
    find: &'a str,
    handler: &'a mut Handler<'h>,
    layout: Option<Layout>,
    font: Option<HFONT>,
}

/// Shows the preview over `owner`; returns when it is closed.
pub fn show(hinst: HINSTANCE, owner: HWND, kind: Kind, p: &Payload, find: &str, handler: &mut Handler) {
    let (text, image, title) = content(kind, p);
    let mut ctx = Ctx {
        payload: p,
        text: text.map(|t| t.encode_utf16().collect()),
        image,
        title,
        find,
        handler,
        layout: None,
        font: None,
    };
    unsafe {
        let r = DialogBoxParamW(
            Some(hinst),
            res::int_resource(IDD_PREVIEW),
            Some(owner),
            Some(dlg_proc),
            LPARAM(&mut ctx as *mut Ctx as isize),
        );
        if r <= 0 {
            crate::dlog!("preview: {}", windows::core::Error::from_thread());
        }
        if let Some(f) = ctx.font {
            let _ = DeleteObject(f.into());
        }
    }
}

/// What the window shows: text (file lists as one path per line) or an image,
/// and its title.
fn content(kind: Kind, p: &Payload) -> (Option<String>, Option<Pixels>, String) {
    let crlf = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
    match capture::export_bytes(kind, p) {
        Some(("png", png)) => match imaging::decode(&png) {
            Ok(px) => {
                let title = strings::preview_image_title(px.width, px.height);
                (None, Some(over_white(px)), title)
            }
            Err(e) => (Some(e), None, strings::PREVIEW_TITLE.into()),
        },
        Some((_, bytes)) => {
            let text = crlf(&String::from_utf8_lossy(&bytes));
            let title = strings::preview_text_title(kind, text.lines().count());
            (Some(text), None, title)
        }
        None => (Some(String::new()), None, strings::PREVIEW_TITLE.into()),
    }
}

/// Blends a straight-alpha BGRA image over white.
fn over_white(mut px: Pixels) -> Pixels {
    for p in px.data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
    px
}

/// Case-insensitive search that keeps positions: each UTF-16 unit folds to
/// one unit (characters whose lowercase is longer stay as they are).
fn fold(u: u16) -> u16 {
    match char::from_u32(u as u32) {
        Some(c) => {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(lc), None) if (lc as u32) <= 0xFFFF => lc as u16,
                _ => u,
            }
        }
        None => u,
    }
}

/// Where `needle` next occurs in `hay` at or after `from`, wrapping around to
/// the start; None if nowhere.
pub fn find_next(hay: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let needle: Vec<u16> = needle.iter().map(|&u| fold(u)).collect();
    let hit = |i: usize| hay[i..i + needle.len()].iter().zip(&needle).all(|(&a, &b)| fold(a) == b);
    let last = hay.len() - needle.len();
    let from = from.min(last + 1);
    (from..=last).chain(0..from.min(last + 1)).find(|&i| hit(i))
}

fn edit(hwnd: HWND) -> HWND {
    dlg::item(hwnd, IDC_PV_TEXT).unwrap_or_default()
}

fn init(hwnd: HWND, ctx: &mut Ctx) {
    let t = to_wide(&ctx.title);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
    }
    if let Some(text) = &ctx.text {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
        let face = to_wide("Consolas");
        let font = unsafe {
            CreateFontW(
                -(10 * dpi / 72),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (FIXED_PITCH.0 | FF_MODERN.0) as u32,
                PCWSTR(face.as_ptr()),
            )
        };
        let e = edit(hwnd);
        unsafe {
            if !font.is_invalid() {
                ctx.font = Some(font);
                SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
            }
            SendMessageW(e, EM_SETLIMITTEXT, Some(WPARAM(0)), Some(LPARAM(0)));
            let mut z = text.clone();
            z.push(0);
            let _ = SetWindowTextW(e, PCWSTR(z.as_ptr()));
        }
        unsafe {
            let _ = ShowWindow(dlg::item(hwnd, IDC_PV_IMAGE).unwrap_or_default(), SW_HIDE);
        }
        dlg::set_text(hwnd, IDC_PV_FIND, ctx.find.trim());
    } else {
        for id in [IDC_PV_TEXT, IDC_PV_FIND_LABEL, IDC_PV_FIND, IDOK.0] {
            unsafe {
                let _ = ShowWindow(dlg::item(hwnd, id).unwrap_or_default(), SW_HIDE);
            }
        }
    }
    ctx.layout = Some(Layout::new(
        hwnd,
        &[
            (IDC_PV_TEXT, GROW_X | GROW_Y),
            (IDC_PV_IMAGE, GROW_X | GROW_Y),
            (IDC_PV_FIND_LABEL, MOVE_Y),
            (IDC_PV_FIND, MOVE_Y),
            (IDOK.0, MOVE_Y),
            (IDC_PV_COPY, MOVE_X | MOVE_Y),
            (IDCANCEL.0, MOVE_X | MOVE_Y),
        ],
    ));
    if ctx.text.is_some() && !ctx.find.trim().is_empty() {
        find(hwnd, ctx, false);
    }
}

/// Selects the next match of the Find text in the text.
fn find(hwnd: HWND, ctx: &Ctx, beep: bool) {
    let Some(text) = &ctx.text else { return };
    let needle: Vec<u16> = dlg::raw_text(hwnd, IDC_PV_FIND).encode_utf16().collect();
    let e = edit(hwnd);
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        SendMessageW(
            e,
            EM_GETSEL,
            Some(WPARAM(&mut start as *mut u32 as usize)),
            Some(LPARAM(&mut end as *mut u32 as isize)),
        );
    }
    // From just after the start of the current selection, so a match is
    // never found twice in a row.
    let from = if end > start { start as usize + 1 } else { end as usize };
    match find_next(text, &needle, from) {
        Some(i) => unsafe {
            SendMessageW(e, EM_SETSEL, Some(WPARAM(i)), Some(LPARAM((i + needle.len()) as isize)));
            SendMessageW(e, EM_SCROLLCARET, None, None);
        },
        None if beep && !needle.is_empty() => {
            dlg::message(
                hwnd,
                &strings::preview_not_found(&dlg::raw_text(hwnd, IDC_PV_FIND)),
                strings::PREVIEW_TITLE,
                MB_OK | MB_ICONINFORMATION,
            );
        }
        None => {}
    }
}

/// Draws the image fitted into the control, never larger than it is.
fn draw(ctx: &Ctx, di: &DRAWITEMSTRUCT) {
    let r = di.rcItem;
    unsafe {
        FillRect(di.hDC, &r, GetSysColorBrush(COLOR_BTNFACE));
    }
    let Some(px) = &ctx.image else { return };
    let (cw, ch) = ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32);
    let (w, h) = imaging::fit((px.width, px.height), (cw, ch));
    let dest = RECT { left: r.left + (cw - w) as i32 / 2, top: r.top + (ch - h) as i32 / 2, right: 0, bottom: 0 };
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: px.width as i32,
            biHeight: -(px.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        SetStretchBltMode(di.hDC, HALFTONE);
        let _ = SetBrushOrgEx(di.hDC, 0, 0, None);
        StretchDIBits(
            di.hDC,
            dest.left,
            dest.top,
            w as i32,
            h as i32,
            0,
            0,
            px.width as i32,
            px.height as i32,
            Some(px.data.as_ptr() as *const _),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
            let ctx = &mut *(lparam.0 as *mut Ctx);
            crate::theme::apply_dialog(hwnd);
            init(hwnd, ctx);
            dlg::to_front(hwnd);
            let focus = if ctx.text.is_some() { IDC_PV_TEXT } else { IDC_PV_COPY };
            let _ = SetFocus(dlg::item(hwnd, focus));
            return 0;
        }
        let ctx = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
        if ctx.is_null() {
            return 0;
        }
        let ctx = &mut *ctx;
        match msg {
            dlg::WM_DLG_FRONT => {
                foreground::bring_to_front(hwnd);
                1
            }
            WM_COMMAND => {
                match (wparam.0 & 0xFFFF) as i32 {
                    // Enter, or the Next button.
                    id if id == IDOK.0 => find(hwnd, ctx, true),
                    id if id == IDCANCEL.0 => {
                        let _ = EndDialog(hwnd, 1);
                    }
                    IDC_PV_COPY => match (ctx.handler)(Request::Copy(ctx.payload)) {
                        Ok(()) => {
                            let _ = EndDialog(hwnd, 1);
                        }
                        Err(e) => {
                            dlg::message(hwnd, &strings::copy_failed(&e), strings::PREVIEW_TITLE, MB_OK | MB_ICONERROR);
                        }
                    },
                    _ => {}
                }
                1
            }
            WM_DRAWITEM => {
                let di = &*(lparam.0 as *const DRAWITEMSTRUCT);
                if di.CtlID == IDC_PV_IMAGE as u32 {
                    draw(ctx, di);
                }
                1
            }
            WM_SIZE => {
                if let Some(l) = &ctx.layout {
                    l.apply(hwnd, (lparam.0 & 0xFFFF) as i32, ((lparam.0 >> 16) & 0xFFFF) as i32);
                }
                1
            }
            WM_GETMINMAXINFO => {
                if let Some(l) = &ctx.layout {
                    l.limit(lparam);
                }
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn find_next_folds_case_and_wraps() {
        let hay = w("Ärla abc ÄRLA abc");
        assert_eq!(find_next(&hay, &w("ärla"), 0), Some(0));
        assert_eq!(find_next(&hay, &w("ärla"), 1), Some(9));
        assert_eq!(find_next(&hay, &w("ärla"), 10), Some(0), "wraps");
        assert_eq!(find_next(&hay, &w("ABC"), 6), Some(14));
        assert_eq!(find_next(&hay, &w("xyz"), 0), None);
        assert_eq!(find_next(&hay, &w(""), 0), None);
        assert_eq!(find_next(&w("ab"), &w("abc"), 0), None);
        assert_eq!(find_next(&hay, &w("abc"), 99), Some(5), "past the end starts over");
    }

    #[test]
    fn images_are_blended_over_white() {
        let px = Pixels { width: 2, height: 1, data: vec![0, 0, 0, 0, 10, 20, 30, 255] };
        let px = over_white(px);
        assert_eq!(px.data, [255, 255, 255, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn content_of_text_and_files() {
        let p = Payload { text: Some("a\nb".into()), formats: Vec::new() };
        let (text, image, _) = content(Kind::Text, &p);
        assert_eq!(text.as_deref(), Some("a\r\nb"));
        assert!(image.is_none());
        let hdrop = capture::history_payload(Kind::Files, None, Some(crate::capture::tests::hdrop(&["C:\\x.txt"])));
        let (text, _, _) = content(Kind::Files, &hdrop);
        assert_eq!(text.as_deref(), Some("C:\\x.txt\r\n"));
    }
}
