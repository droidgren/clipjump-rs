//! A small popup near the mouse that never takes focus (PLAN.md §4).
//!
//! Used for the copy toast and the paste-mode preview. It is a layered,
//! topmost, click-through tool window drawn into a 32-bit DIB and shown with
//! `UpdateLayeredWindow`, so it can have antialiased rounded corners. Text is
//! drawn with GDI and sized for the monitor's DPI.

use std::ffi::c_void;

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, CreateFontIndirectW, DIB_RGB_COLORS, DT_CALCRECT, DT_EDITCONTROL, DT_EXPANDTABS, DT_NOPREFIX,
    DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, FW_SEMIBOLD, GdiFlush, GetDC, GetMonitorInfoW, HFONT, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, NONCLIENTMETRICSW, RegisterClassExW,
    SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::dlog;

const CLASS_NAME: PCWSTR = w!("clipjump-rs.popup");

/// Colors as 0xRRGGBB. A dark scheme reads well on light and dark desktops.
const BG: u32 = 0x2B2B2B;
const BORDER: u32 = 0x4A4A4A;
pub const FG: u32 = 0xF3F3F3;
/// Header colors for the paste-mode preview.
pub const ACCENT: u32 = 0x8CC8FF;
pub const ACCENT_CANCEL: u32 = 0xF2C46D;
pub const ACCENT_DELETE: u32 = 0xFF8A80;
/// Secondary text, such as hints.
pub const DIM: u32 = 0xB4B4B4;

/// Sizes in pixels at 96 DPI.
const PAD_X: i32 = 12;
const PAD_Y: i32 = 7;
const RADIUS: i32 = 6;
const MAX_TEXT_WIDTH: i32 = 480;
/// Space between blocks.
const GAP: i32 = 4;
/// Distance from the mouse pointer, so the popup doesn't sit under it.
const OFFSET_X: i32 = 16;
const OFFSET_Y: i32 = 20;

/// A paragraph of the popup, drawn below the previous one.
#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    pub text: &'a str,
    pub color: u32,
    pub bold: bool,
}

impl<'a> Block<'a> {
    pub fn plain(text: &'a str) -> Block<'a> {
        Block { text, color: FG, bold: false }
    }
}

/// The message font at one DPI, regular and semibold.
struct Fonts {
    dpi: u32,
    regular: HFONT,
    bold: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(HGDIOBJ::from(self.regular));
            let _ = DeleteObject(HGDIOBJ::from(self.bold));
        }
    }
}

pub struct Popup {
    hwnd: HWND,
    fonts: Option<Fonts>,
}

impl Popup {
    pub fn new(hinst: HINSTANCE) -> windows::core::Result<Popup> {
        unsafe {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            // Fails harmlessly if already registered; CreateWindowExW then reports any real problem.
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                CLASS_NAME,
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst),
                None,
            )?;
            Ok(Popup { hwnd, fonts: None })
        }
    }

    /// Shows `text` near `anchor` (screen coordinates, usually the mouse) on
    /// the anchor's monitor, without activating it.
    pub fn show_text(&mut self, text: &str, anchor: POINT) {
        self.show(&[Block::plain(text)], anchor);
    }

    /// Shows the blocks one below the other near `anchor`.
    pub fn show(&mut self, blocks: &[Block], anchor: POINT) {
        if let Err(e) = self.render(blocks, anchor) {
            dlog!("popup: {e}");
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn fonts_for(&mut self, dpi: u32) -> (HFONT, HFONT) {
        if let Some(f) = &self.fonts
            && f.dpi == dpi
        {
            return (f.regular, f.bold);
        }
        let mut ncm = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let fonts = unsafe {
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                ncm.cbSize,
                Some(&mut ncm as *mut _ as *mut c_void),
                0,
                dpi,
            );
            let regular = CreateFontIndirectW(&ncm.lfMessageFont);
            let mut lf = ncm.lfMessageFont;
            lf.lfWeight = FW_SEMIBOLD.0 as i32;
            let bold = CreateFontIndirectW(&lf);
            Fonts { dpi, regular, bold }
        };
        let r = (fonts.regular, fonts.bold);
        self.fonts = Some(fonts); // drops the old ones
        r
    }

    fn render(&mut self, blocks: &[Block], anchor: POINT) -> Result<(), String> {
        unsafe {
            let mon = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return Err("GetMonitorInfoW failed".into());
            }
            let work = mi.rcWork;
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let px = |v: i32| (v * dpi as i32 + 48) / 96;

            let (regular, bold) = self.fonts_for(dpi);
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let old_font = SelectObject(mem, regular.into());

            // Measure each block, wrapping at the max width (or the monitor's, if smaller).
            let flags = DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_EXPANDTABS;
            let max_w = px(MAX_TEXT_WIDTH).min(work.right - work.left - 2 * px(PAD_X)).max(1);
            let mut texts: Vec<Vec<u16>> = blocks.iter().map(|b| b.text.encode_utf16().collect()).collect();
            let mut sizes = Vec::with_capacity(blocks.len());
            for (b, t) in blocks.iter().zip(texts.iter_mut()) {
                SelectObject(mem, if b.bold { bold } else { regular }.into());
                let mut tr = RECT { left: 0, top: 0, right: max_w, bottom: 0 };
                DrawTextW(mem, t, &mut tr, flags | DT_CALCRECT);
                sizes.push((tr.right.min(max_w), tr.bottom));
            }
            let text_w = sizes.iter().map(|s| s.0).max().unwrap_or(0);
            let text_h: i32 = sizes.iter().map(|s| s.1).sum::<i32>() + px(GAP) * (blocks.len() as i32 - 1).max(0);
            let w = text_w + 2 * px(PAD_X);
            let h = (text_h + 2 * px(PAD_Y)).min(work.bottom - work.top);

            let pos = place(anchor, (w, h), work, (px(OFFSET_X), px(OFFSET_Y)));

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let result = match CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bmp) if !bits.is_null() => {
                    let old_bmp = SelectObject(mem, bmp.into());
                    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
                    pixels.fill(0xFF00_0000 | BG);
                    SetBkMode(mem, TRANSPARENT);
                    let mut top = px(PAD_Y);
                    let bottom = h - px(PAD_Y);
                    for ((b, t), &(_, bh)) in blocks.iter().zip(texts.iter_mut()).zip(&sizes) {
                        if top >= bottom {
                            break;
                        }
                        SelectObject(mem, if b.bold { bold } else { regular }.into());
                        SetTextColor(mem, colorref(b.color));
                        let mut dr =
                            RECT { left: px(PAD_X), top, right: px(PAD_X) + text_w, bottom: (top + bh).min(bottom) };
                        DrawTextW(mem, t, &mut dr, flags);
                        top += bh + px(GAP);
                    }
                    let _ = GdiFlush();
                    shape(pixels, w, h, px(RADIUS) as f32, px(1).max(1) as f32);

                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let r = UpdateLayeredWindow(
                        self.hwnd,
                        Some(screen),
                        Some(&pos),
                        Some(&SIZE { cx: w, cy: h }),
                        Some(mem),
                        Some(&POINT { x: 0, y: 0 }),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    )
                    .map_err(|e| format!("UpdateLayeredWindow: {e}"));
                    SelectObject(mem, old_bmp);
                    let _ = DeleteObject(bmp.into());
                    r
                }
                Ok(bmp) => {
                    let _ = DeleteObject(bmp.into());
                    Err("CreateDIBSection returned no bits".into())
                }
                Err(e) => Err(format!("CreateDIBSection: {e}")),
            };
            SelectObject(mem, old_font);
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            result?;

            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Ok(())
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        // `fonts` is dropped after the window is gone.
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn colorref(rgb: u32) -> COLORREF {
    // COLORREF is 0x00BBGGRR.
    COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
}

/// Below and right of the anchor; flipped above or left where it would leave
/// the work area, then clamped into it.
fn place(anchor: POINT, (w, h): (i32, i32), work: RECT, (dx, dy): (i32, i32)) -> POINT {
    let mut x = anchor.x + dx;
    let mut y = anchor.y + dy;
    if x + w > work.right {
        x = anchor.x - dx - w;
    }
    if y + h > work.bottom {
        y = anchor.y - dy / 2 - h;
    }
    POINT {
        x: x.clamp(work.left, (work.right - w).max(work.left)),
        y: y.clamp(work.top, (work.bottom - h).max(work.top)),
    }
}

/// How much of the pixel centered at (px, py) lies inside a rounded rectangle.
/// The distance to the nearest point of the inner rectangle shrunk by `r`
/// is the distance from the rounded corner's center, or from the edge.
fn coverage(px: f32, py: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
    let r = r.max(0.5);
    let cx = px.clamp(x0 + r, (x1 - r).max(x0 + r));
    let cy = py.clamp(y0 + r, (y1 - r).max(y0 + r));
    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
    (r - d + 0.5).clamp(0.0, 1.0)
}

/// Gives the drawn pixels their final shape: a `border`-wide outline and
/// antialiased rounded corners, as premultiplied alpha. GDI leaves alpha
/// undefined where it drew text, so the alpha is set here for every pixel.
fn shape(pixels: &mut [u32], w: i32, h: i32, radius: f32, border: f32) {
    let (wf, hf) = (w as f32, h as f32);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let outer = coverage(px, py, (0.0, 0.0, wf, hf), radius);
            if outer <= 0.0 {
                pixels[i] = 0;
                continue;
            }
            let inner = coverage(px, py, (border, border, wf - border, hf - border), radius - border);
            let c = mix(BORDER, pixels[i] & 0xFF_FFFF, inner);
            pixels[i] = premultiply(c, outer);
        }
    }
}

/// `a` where t = 0, `b` where t = 1.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xFF) as f32, ((b >> s) & 0xFF) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn premultiply(rgb: u32, alpha: f32) -> u32 {
    let a = (alpha * 255.0).round() as u32;
    let ch = |s: u32| ((((rgb >> s) & 0xFF) * a + 127) / 255) << s;
    (a << 24) | ch(16) | ch(8) | ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn placement() {
        assert_eq!(place(POINT { x: 100, y: 100 }, (200, 40), WORK, (16, 20)), POINT { x: 116, y: 120 });
        // Near the right edge: flips to the left of the pointer.
        assert_eq!(place(POINT { x: 1900, y: 100 }, (200, 40), WORK, (16, 20)), POINT { x: 1684, y: 120 });
        // Near the bottom: flips above.
        assert_eq!(place(POINT { x: 100, y: 1030 }, (200, 40), WORK, (16, 20)), POINT { x: 116, y: 980 });
        // Larger than the work area: pinned to its top-left.
        assert_eq!(place(POINT { x: 5, y: 5 }, (3000, 40), WORK, (16, 20)).x, 0);
    }

    #[test]
    fn coverage_inside_outside_and_corner() {
        let r = (0.0, 0.0, 100.0, 30.0);
        assert_eq!(coverage(50.5, 15.5, r, 6.0), 1.0);
        assert_eq!(coverage(0.5, 15.5, r, 6.0), 1.0); // edge pixel, straight part
        assert_eq!(coverage(0.5, 0.5, r, 6.0), 0.0); // outside the rounded corner
        let c = coverage(1.5, 1.5, r, 6.0);
        assert!(c > 0.0 && c < 1.0, "{c}");
    }

    #[test]
    fn shape_sets_alpha_everywhere_inside() {
        let (w, h) = (40, 20);
        let mut p = vec![0xFF00_0000 | BG; (w * h) as usize];
        p[(10 * w + 20) as usize] = FG; // a "text" pixel with alpha 0, as GDI leaves it
        shape(&mut p, w, h, 6.0, 1.0);
        assert_eq!(p[(10 * w + 20) as usize], 0xFF00_0000 | FG);
        assert_eq!(p[(10 * w + 10) as usize], 0xFF00_0000 | BG);
        assert_eq!(p[(10 * w) as usize], 0xFF00_0000 | BORDER); // left border
        assert_eq!(p[0], 0); // corner
    }

    #[test]
    fn color_helpers() {
        assert_eq!(colorref(0x112233), COLORREF(0x332211));
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(premultiply(0xFF8000, 0.5), 0x8080_4000);
    }
}
