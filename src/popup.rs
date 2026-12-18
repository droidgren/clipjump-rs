//! A small popup near the mouse that never takes focus (PLAN.md §4).
//!
//! Used for the copy toast and the paste-mode preview. It is a layered,
//! topmost, click-through tool window drawn into a 32-bit DIB and shown with
//! `UpdateLayeredWindow`, so it can have antialiased rounded corners. Text is
//! drawn with GDI and images are scaled with WIC, both sized for the DPI of
//! the monitor the popup appears on.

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
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, HWND_TOPMOST, IsWindowVisible, NONCLIENTMETRICSW,
    RegisterClassExW, SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_GETOBJECT, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::imaging::{self, Pixels};
use crate::theme::{self, Palette};
use crate::{a11y, dlog};

const CLASS_NAME: PCWSTR = w!("clipjump-rs.popup");

/// A text color, taken from the light or dark palette (`theme`) when drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Fg,
    Accent,
    Cancel,
    Delete,
    Dim,
}

impl Tone {
    fn rgb(self, p: &Palette) -> u32 {
        match self {
            Tone::Fg => p.fg,
            Tone::Accent => p.accent,
            Tone::Cancel => p.cancel,
            Tone::Delete => p.delete,
            Tone::Dim => p.dim,
        }
    }
}

pub const FG: Tone = Tone::Fg;
/// Header colors for the paste-mode preview.
pub const ACCENT: Tone = Tone::Accent;
pub const ACCENT_CANCEL: Tone = Tone::Cancel;
pub const ACCENT_DELETE: Tone = Tone::Delete;
/// Secondary text, such as hints.
pub const DIM: Tone = Tone::Dim;

/// The smallest and largest `preview_font_size`, in points.
pub const MIN_FONT_PT: u32 = 6;
pub const MAX_FONT_PT: u32 = 36;

/// Sizes in pixels at 96 DPI.
const PAD_X: i32 = 12;
const PAD_Y: i32 = 7;
const RADIUS: i32 = 6;
const MAX_TEXT_WIDTH: i32 = 480;
/// Images are shrunk to fit this box, and never enlarged.
const MAX_IMAGE_WIDTH: i32 = MAX_TEXT_WIDTH;
const MAX_IMAGE_HEIGHT: i32 = 320;
/// Space between blocks.
const GAP: i32 = 4;
/// Distance from the mouse pointer, so the popup doesn't sit under it.
const OFFSET_X: i32 = 16;
const OFFSET_Y: i32 = 20;
/// Space between the text cursor and the popup.
const CARET_GAP: i32 = 4;

/// Where the popup goes, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Below and right of the mouse pointer.
    Mouse(POINT),
    /// Below the text cursor, or above it where there is no room.
    Caret(RECT),
    /// Top-left corner exactly here (kept inside the monitor's work area).
    Fixed(POINT),
}

impl Anchor {
    /// The point that decides the monitor.
    fn point(self) -> POINT {
        match self {
            Anchor::Mouse(p) | Anchor::Fixed(p) => p,
            Anchor::Caret(r) => POINT { x: r.left, y: r.bottom },
        }
    }
}

/// A paragraph of the popup, drawn below the previous one.
#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    pub text: &'a str,
    pub color: Tone,
    pub bold: bool,
}

impl<'a> Block<'a> {
    pub fn plain(text: &'a str) -> Block<'a> {
        Block { text, color: FG, bold: false }
    }
}

/// One part of the popup, drawn below the previous one.
#[derive(Clone, Copy)]
pub enum Item<'a> {
    Text(Block<'a>),
    /// Straight-alpha BGRA, shrunk to fit if needed.
    Image(&'a Pixels),
}

/// The message font at one DPI and size, regular and semibold.
struct Fonts {
    dpi: u32,
    pt: u32,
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
    /// The text size in points; 0 = Windows' message font size.
    font_pt: u32,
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
            Ok(Popup { hwnd, fonts: None, font_pt: 0 })
        }
    }

    /// Shows `text` near `anchor` (screen coordinates, usually the mouse) on
    /// the anchor's monitor, without activating it.
    pub fn show_text(&mut self, text: &str, anchor: POINT) {
        self.show(&[Item::Text(Block::plain(text))], Anchor::Mouse(anchor));
    }

    /// Shows the items one below the other at `anchor`.
    pub fn show(&mut self, items: &[Item], anchor: Anchor) {
        if let Err(e) = self.render(items, anchor) {
            dlog!("popup: {e}");
            return;
        }
        let text: Vec<&str> = items
            .iter()
            .filter_map(|i| match i {
                Item::Text(b) => Some(b.text),
                Item::Image(_) => None,
            })
            .collect();
        a11y::announce(self.hwnd, &text.join("\n"));
    }

    /// The text size in points from now on; 0 = Windows' message font size.
    pub fn set_font_size(&mut self, pt: u32) {
        self.font_pt = if pt == 0 { 0 } else { pt.clamp(MIN_FONT_PT, MAX_FONT_PT) };
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    /// Where the popup is on the screen, if it is showing.
    pub fn rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe { (IsWindowVisible(self.hwnd).as_bool() && GetWindowRect(self.hwnd, &mut r).is_ok()).then_some(r) }
    }

    fn fonts_for(&mut self, dpi: u32) -> (HFONT, HFONT) {
        let pt = self.font_pt;
        if let Some(f) = &self.fonts
            && f.dpi == dpi
            && f.pt == pt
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
            let mut lf = ncm.lfMessageFont;
            if pt != 0 {
                lf.lfHeight = -(((pt * dpi + 36) / 72) as i32);
                lf.lfWidth = 0;
            }
            let regular = CreateFontIndirectW(&lf);
            lf.lfWeight = FW_SEMIBOLD.0 as i32;
            let bold = CreateFontIndirectW(&lf);
            Fonts { dpi, pt, regular, bold }
        };
        let r = (fonts.regular, fonts.bold);
        self.fonts = Some(fonts); // drops the old ones
        r
    }

    fn render(&mut self, items: &[Item], anchor: Anchor) -> Result<(), String> {
        unsafe {
            let mon = MonitorFromPoint(anchor.point(), MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return Err("GetMonitorInfoW failed".into());
            }
            let work = mi.rcWork;
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let px = |v: i32| (v * dpi as i32 + 48) / 96;

            let (regular, bold) = self.fonts_for(dpi);
            let pal = theme::palette();
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let old_font = SelectObject(mem, regular.into());

            // Measure each item: text wraps at the max width (or the monitor's,
            // if smaller); images shrink to fit their box.
            let flags = DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_EXPANDTABS;
            let max_w = px(MAX_TEXT_WIDTH).min(work.right - work.left - 2 * px(PAD_X)).max(1);
            let image_box = (
                max_w.min(px(MAX_IMAGE_WIDTH)) as u32,
                px(MAX_IMAGE_HEIGHT).min((work.bottom - work.top) / 2).max(1) as u32,
            );
            let mut parts: Vec<Part> = Vec::with_capacity(items.len());
            for item in items {
                parts.push(match *item {
                    Item::Text(b) => {
                        let mut t: Vec<u16> = b.text.encode_utf16().collect();
                        SelectObject(mem, if b.bold { bold } else { regular }.into());
                        let mut tr = RECT { left: 0, top: 0, right: max_w, bottom: 0 };
                        DrawTextW(mem, &mut t, &mut tr, flags | DT_CALCRECT);
                        Part::Text(b, t, (tr.right.min(max_w), tr.bottom))
                    }
                    Item::Image(img) => match fit_image(img, image_box) {
                        Ok(p) => Part::Image(p),
                        Err(e) => {
                            dlog!("popup image: {e}");
                            continue;
                        }
                    },
                });
            }
            let text_w = parts.iter().map(|p| p.size().0).max().unwrap_or(0);
            let text_h: i32 = parts.iter().map(|p| p.size().1).sum::<i32>() + px(GAP) * (parts.len() as i32 - 1).max(0);
            let w = text_w + 2 * px(PAD_X);
            let h = (text_h + 2 * px(PAD_Y)).min(work.bottom - work.top);

            let pos = place(anchor, (w, h), work, (px(OFFSET_X), px(OFFSET_Y)), px(CARET_GAP));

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
                    pixels.fill(0xFF00_0000 | pal.bg);
                    SetBkMode(mem, TRANSPARENT);
                    let mut top = px(PAD_Y);
                    let bottom = h - px(PAD_Y);
                    for part in &mut parts {
                        if top >= bottom {
                            break;
                        }
                        let bh = part.size().1;
                        match part {
                            Part::Text(b, t, _) => {
                                SelectObject(mem, if b.bold { bold } else { regular }.into());
                                SetTextColor(mem, theme::colorref(b.color.rgb(pal)));
                                let mut dr = RECT {
                                    left: px(PAD_X),
                                    top,
                                    right: px(PAD_X) + text_w,
                                    bottom: (top + bh).min(bottom),
                                };
                                DrawTextW(mem, t, &mut dr, flags);
                            }
                            Part::Image(img) => {
                                // GDI may still be drawing earlier text into the bits.
                                let _ = GdiFlush();
                                blit(pixels, w, img, px(PAD_X), top, bottom);
                            }
                        }
                        top += bh + px(GAP);
                    }
                    let _ = GdiFlush();
                    shape(pixels, w, h, px(RADIUS) as f32, px(1).max(1) as f32, pal.border);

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
        a11y::forget(self.hwnd);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
        // `fonts` is dropped after the window is gone.
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_GETOBJECT
        && let Some(r) = a11y::on_get_object(hwnd, wparam, lparam)
    {
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// A measured item.
enum Part<'a> {
    Text(Block<'a>, Vec<u16>, (i32, i32)),
    /// Premultiplied, at its final size.
    Image(Pixels),
}

impl Part<'_> {
    fn size(&self) -> (i32, i32) {
        match self {
            Part::Text(_, _, s) => *s,
            Part::Image(p) => (p.width as i32, p.height as i32),
        }
    }
}

/// The image premultiplied and shrunk to fit `max` (device pixels).
fn fit_image(img: &Pixels, max: (u32, u32)) -> Result<Pixels, String> {
    let mut pre = Pixels { width: img.width, height: img.height, data: img.data.clone() };
    imaging::premultiply(&mut pre.data);
    let (w, h) = imaging::fit((img.width, img.height), max);
    imaging::scale(&pre, w, h)
}

/// Draws a premultiplied image over the popup's pixels (0x00RRGGBB, alpha
/// set later by `shape`) at (x, y), clipped at row `bottom`.
fn blit(pixels: &mut [u32], w: i32, img: &Pixels, x: i32, y: i32, bottom: i32) {
    let iw = img.width as i32;
    for row in 0..(img.height as i32).min(bottom - y) {
        for col in 0..iw.min(w - x) {
            let s = ((row * iw + col) * 4) as usize;
            let i = ((y + row) * w + x + col) as usize;
            let src = &img.data[s..s + 4];
            pixels[i] = over(pixels[i], [src[0], src[1], src[2]], src[3]);
        }
    }
}

/// A premultiplied BGR source with alpha `a` drawn over the color `dst`.
fn over(dst: u32, src_bgr: [u8; 3], a: u8) -> u32 {
    let inv = 255 - a as u32;
    let ch = |shift: u32, s: u8| (s as u32 + (((dst >> shift) & 0xFF) * inv + 127) / 255).min(255) << shift;
    ch(0, src_bgr[0]) | ch(8, src_bgr[1]) | ch(16, src_bgr[2])
}

/// The popup's top-left corner, clamped into the work area. By the mouse it
/// goes below and right, flipped above or left where it would leave the work
/// area; by the caret it goes below, or above where there is no room.
fn place(anchor: Anchor, (w, h): (i32, i32), work: RECT, (dx, dy): (i32, i32), gap: i32) -> POINT {
    let (x, y) = match anchor {
        Anchor::Mouse(p) => {
            let x = if p.x + dx + w > work.right { p.x - dx - w } else { p.x + dx };
            let y = if p.y + dy + h > work.bottom { p.y - dy / 2 - h } else { p.y + dy };
            (x, y)
        }
        Anchor::Caret(r) => {
            let y = if r.bottom + gap + h > work.bottom { r.top - gap - h } else { r.bottom + gap };
            (r.left, y)
        }
        Anchor::Fixed(p) => (p.x, p.y),
    };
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
fn shape(pixels: &mut [u32], w: i32, h: i32, radius: f32, border: f32, border_rgb: u32) {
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
            let c = mix(border_rgb, pixels[i] & 0xFF_FFFF, inner);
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
        let mouse = |x, y| Anchor::Mouse(POINT { x, y });
        let at = |a, size| place(a, size, WORK, (16, 20), 4);
        assert_eq!(at(mouse(100, 100), (200, 40)), POINT { x: 116, y: 120 });
        // Near the right edge: flips to the left of the pointer.
        assert_eq!(at(mouse(1900, 100), (200, 40)), POINT { x: 1684, y: 120 });
        // Near the bottom: flips above.
        assert_eq!(at(mouse(100, 1030), (200, 40)), POINT { x: 116, y: 980 });
        // Larger than the work area: pinned to its top-left.
        assert_eq!(at(mouse(5, 5), (3000, 40)).x, 0);
    }

    #[test]
    fn placement_at_caret_and_fixed() {
        let caret = |l, t| Anchor::Caret(RECT { left: l, top: t, right: l + 1, bottom: t + 18 });
        let at = |a, size| place(a, size, WORK, (16, 20), 4);
        assert_eq!(at(caret(300, 200), (200, 40)), POINT { x: 300, y: 222 });
        // No room below: above the caret.
        assert_eq!(at(caret(300, 1010), (200, 40)), POINT { x: 300, y: 966 });
        // At the right edge: shifted left to fit.
        assert_eq!(at(caret(1900, 200), (200, 40)), POINT { x: 1720, y: 222 });
        assert_eq!(at(Anchor::Fixed(POINT { x: 40, y: 50 }), (200, 40)), POINT { x: 40, y: 50 });
        assert_eq!(at(Anchor::Fixed(POINT { x: -500, y: 5000 }), (200, 40)), POINT { x: 0, y: 1000 });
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
        let d = theme::DARK;
        let mut p = vec![0xFF00_0000 | d.bg; (w * h) as usize];
        p[(10 * w + 20) as usize] = d.fg; // a "text" pixel with alpha 0, as GDI leaves it
        shape(&mut p, w, h, 6.0, 1.0, d.border);
        assert_eq!(p[(10 * w + 20) as usize], 0xFF00_0000 | d.fg);
        assert_eq!(p[(10 * w + 10) as usize], 0xFF00_0000 | d.bg);
        assert_eq!(p[(10 * w) as usize], 0xFF00_0000 | d.border); // left border
        assert_eq!(p[0], 0); // corner
    }

    #[test]
    fn images_are_drawn_over_the_background_and_clipped() {
        // 3 x 2 popup; a 2 x 2 image at (1, 0), clipped at row 1.
        let mut p = vec![0x0000_00FF; 6]; // blue background
        let img = Pixels { width: 2, height: 2, data: vec![0, 0, 255, 255, 0, 0, 0, 0, 9, 9, 9, 255, 9, 9, 9, 255] };
        blit(&mut p, 3, &img, 1, 0, 1);
        assert_eq!(p, [0xFF, 0xFF_0000, 0xFF, 0xFF, 0xFF, 0xFF]);
        // Half-transparent red (premultiplied) over blue.
        assert_eq!(over(0x0000FF, [0, 0, 128], 128), 0x80007F);
    }

    #[test]
    fn color_helpers() {
        assert_eq!(Tone::Delete.rgb(&theme::LIGHT), theme::LIGHT.delete);
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(premultiply(0xFF8000, 0.5), 0x8080_4000);
    }
}
