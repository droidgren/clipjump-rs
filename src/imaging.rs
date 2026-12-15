//! Images through WIC, the Windows Imaging Component (PLAN.md §4): decoding
//! clipboard DIBs and PNGs, encoding PNG for storage, scaling thumbnails, and
//! making the CF_DIB that is pasted next to a stored PNG.
//!
//! `Pixels` are 32-bit BGRA with straight (not premultiplied) alpha, in
//! top-down rows without padding. The pure helpers (DIB headers, fitting,
//! alpha) are unit-tested; the WIC calls run in normal tests too, since they
//! don't touch the clipboard.

use std::cell::RefCell;

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapSource, IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STREAM_SEEK_CUR,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::core::Interface;

/// Largest image decoded, in pixels (256 MB of BGRA).
const MAX_PIXELS: u64 = 1 << 26;

/// Stored thumbnails fit in this box (device pixels). Twice the preview's
/// largest size at 100 %, so the preview stays sharp up to 200 %.
pub const THUMB_MAX: (u32, u32) = (960, 720);

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Pixels {
    pub fn is_opaque(&self) -> bool {
        self.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255)
    }
}

thread_local! {
    static FACTORY: RefCell<Option<IWICImagingFactory>> = const { RefCell::new(None) };
}

/// This thread's WIC factory. Joins COM's multithreaded apartment if the
/// thread isn't in an apartment yet; on a thread that already is (the UI
/// thread is single-threaded), that call fails harmlessly.
fn factory() -> Result<IWICImagingFactory, String> {
    FACTORY.with(|cell| {
        if let Some(f) = &*cell.borrow() {
            return Ok(f.clone());
        }
        let f: IWICImagingFactory = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        }
        .map_err(|e| format!("Windows Imaging Component: {e}"))?;
        *cell.borrow_mut() = Some(f.clone());
        Ok(f)
    })
}

fn wic(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Decodes an image file in memory (PNG, BMP, JPEG, ...).
pub fn decode(bytes: &[u8]) -> Result<Pixels, String> {
    let f = factory()?;
    unsafe {
        let stream = f.CreateStream().map_err(wic("CreateStream"))?;
        // WIC reads `bytes` in place; they outlive the decoder below.
        stream.InitializeFromMemory(bytes).map_err(wic("InitializeFromMemory"))?;
        let dec = f
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(wic("cannot decode the image"))?;
        let frame = dec.GetFrame(0).map_err(wic("GetFrame"))?;
        let bgra =
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &frame).map_err(wic("WICConvertBitmapSource"))?;
        copy_pixels(&bgra)
    }
}

/// Decodes a CF_DIB or CF_DIBV5: a BMP file without its 14-byte file header.
pub fn decode_dib(dib: &[u8]) -> Result<Pixels, String> {
    let file = bmp_file(dib).ok_or("the clipboard bitmap has an unknown layout")?;
    decode(&file)
}

fn copy_pixels(src: &IWICBitmapSource) -> Result<Pixels, String> {
    let (mut width, mut height) = (0, 0);
    unsafe { src.GetSize(&mut width, &mut height) }.map_err(wic("GetSize"))?;
    if width == 0 || height == 0 {
        return Err("the image is empty".into());
    }
    if width as u64 * height as u64 > MAX_PIXELS {
        return Err(format!("the image is too large ({width} x {height})"));
    }
    let mut data = vec![0u8; width as usize * height as usize * 4];
    unsafe { src.CopyPixels(std::ptr::null(), width * 4, &mut data) }.map_err(wic("CopyPixels"))?;
    Ok(Pixels { width, height, data })
}

/// Encodes as PNG: 24-bit when every pixel is opaque, else 32-bit with alpha.
pub fn encode_png(px: &Pixels) -> Result<Vec<u8>, String> {
    let f = factory()?;
    let opaque = px.is_opaque();
    let rgb: Vec<u8>;
    let (want, stride, buf) = if opaque {
        rgb = px.data.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        (GUID_WICPixelFormat24bppBGR, px.width * 3, rgb.as_slice())
    } else {
        (GUID_WICPixelFormat32bppBGRA, px.width * 4, px.data.as_slice())
    };
    unsafe {
        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).map_err(wic("CreateStreamOnHGlobal"))?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).map_err(wic("PNG encoder"))?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache).map_err(wic("encoder Initialize"))?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).map_err(wic("CreateNewFrame"))?;
        let frame = frame.ok_or("CreateNewFrame returned no frame")?;
        frame.Initialize(None).map_err(wic("frame Initialize"))?;
        frame.SetSize(px.width, px.height).map_err(wic("SetSize"))?;
        let mut format = want;
        frame.SetPixelFormat(&mut format).map_err(wic("SetPixelFormat"))?;
        if format != want {
            return Err("the PNG encoder refused the pixel format".into());
        }
        frame.WritePixels(px.height, stride, buf).map_err(wic("WritePixels"))?;
        frame.Commit().map_err(wic("frame Commit"))?;
        enc.Commit().map_err(wic("encoder Commit"))?;

        let mut len = 0u64;
        stream.Seek(0, STREAM_SEEK_CUR, Some(&mut len)).map_err(wic("Seek"))?;
        let hg = GetHGlobalFromStream(&stream).map_err(wic("GetHGlobalFromStream"))?;
        let p = GlobalLock(hg);
        if p.is_null() {
            return Err("GlobalLock failed".into());
        }
        let out = std::slice::from_raw_parts(p.cast::<u8>(), len as usize).to_vec();
        let _ = GlobalUnlock(hg);
        // The stream frees the memory when it is released.
        Ok(out)
    }
}

/// Scales to `width` x `height` with WIC's Fant filter (a box filter that is
/// good for shrinking). Pass premultiplied pixels, or transparent edges get
/// dark fringes.
pub fn scale(px: &Pixels, width: u32, height: u32) -> Result<Pixels, String> {
    if (width, height) == (px.width, px.height) {
        return Ok(Pixels { width, height, data: px.data.clone() });
    }
    let f = factory()?;
    unsafe {
        let bmp = f
            .CreateBitmapFromMemory(px.width, px.height, &GUID_WICPixelFormat32bppBGRA, px.width * 4, &px.data)
            .map_err(wic("CreateBitmapFromMemory"))?;
        let scaler = f.CreateBitmapScaler().map_err(wic("CreateBitmapScaler"))?;
        scaler.Initialize(&bmp, width, height, WICBitmapInterpolationModeFant).map_err(wic("scaler Initialize"))?;
        copy_pixels(&scaler.cast().map_err(wic("cast"))?)
    }
}

/// A smaller PNG for previews, or None if the image already fits `THUMB_MAX`
/// (the preview then uses the stored image itself).
pub fn thumbnail(px: &Pixels) -> Result<Option<Vec<u8>>, String> {
    let (w, h) = fit((px.width, px.height), THUMB_MAX);
    if (w, h) == (px.width, px.height) {
        return Ok(None);
    }
    let mut pre = Pixels { width: px.width, height: px.height, data: px.data.clone() };
    premultiply(&mut pre.data);
    let mut small = scale(&pre, w, h)?;
    unpremultiply(&mut small.data);
    encode_png(&small).map(Some)
}

/// The largest size with the same aspect ratio that fits in `max`, never
/// larger than the image itself and at least 1 x 1.
pub fn fit((w, h): (u32, u32), (max_w, max_h): (u32, u32)) -> (u32, u32) {
    if w <= max_w && h <= max_h {
        return (w.max(1), h.max(1));
    }
    let s = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    (((w as f64 * s).round() as u32).max(1), ((h as f64 * s).round() as u32).max(1))
}

/// Some programs put 32-bit bitmaps with every alpha byte 0 on the clipboard,
/// meaning "no alpha". Those are made opaque.
pub fn fix_alpha(data: &mut [u8]) {
    if data.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    }
}

pub fn premultiply(data: &mut [u8]) {
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
    }
}

pub fn unpremultiply(data: &mut [u8]) {
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a != 255 && a != 0 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// A BMP file for a CF_DIB/CF_DIBV5: the DIB with a file header in front,
/// whose pixel offset accounts for color masks and the palette.
pub fn bmp_file(dib: &[u8]) -> Option<Vec<u8>> {
    const BI_BITFIELDS: u32 = 3;
    const BI_ALPHABITFIELDS: u32 = 6;
    let u32_at = |i: usize| dib.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let header = u32_at(0)? as usize;
    // BITMAPINFOHEADER (40) or later; the old 12-byte core header isn't used on the clipboard.
    if header < 40 || header > dib.len() {
        return None;
    }
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]) as u32;
    let compression = u32_at(16)?;
    let clr_used = u32_at(32)?;
    let masks = match (header, compression) {
        (40, BI_BITFIELDS) => 12,
        (40, BI_ALPHABITFIELDS) => 16,
        _ => 0,
    };
    let colors = match (clr_used, bit_count) {
        (0, 1..=8) => 1 << bit_count,
        (0, _) => 0,
        (n, 1..=8) => n.min(1 << bit_count),
        (n, _) => n.min(256),
    } as usize;
    let off = 14 + header + masks + colors * 4;
    if off > 14 + dib.len() {
        return None;
    }
    let total = u32::try_from(14 + dib.len()).ok()?;
    let mut f = Vec::with_capacity(14 + dib.len());
    f.extend_from_slice(b"BM");
    f.extend_from_slice(&total.to_le_bytes());
    f.extend_from_slice(&[0; 4]);
    f.extend_from_slice(&(off as u32).to_le_bytes());
    f.extend_from_slice(dib);
    Some(f)
}

/// A CF_DIB for pasting: 24-bit, bottom-up, transparent parts drawn over
/// white. Programs that read CF_DIB disagree on what a fourth byte means, so
/// it is left out; programs that understand alpha read the PNG next to it.
pub fn to_dib(px: &Pixels) -> Vec<u8> {
    let (w, h) = (px.width as usize, px.height as usize);
    let stride = (w * 3 + 3) & !3;
    let mut out = Vec::with_capacity(40 + stride * h);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes()); // positive: bottom-up
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((stride * h) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]); // resolution and palette counts
    for y in (0..h).rev() {
        let row = &px.data[y * w * 4..(y + 1) * w * 4];
        for p in row.as_chunks::<4>().0 {
            let a = p[3] as u32;
            for &c in &p[..3] {
                out.push(((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8);
            }
        }
        out.resize(out.len() + stride - w * 3, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(w: u32, h: u32) -> Pixels {
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let on = (x + y) % 2 == 0;
                data.extend_from_slice(&[if on { 255 } else { 0 }, x as u8, y as u8, if x == 0 { 128 } else { 255 }]);
            }
        }
        Pixels { width: w, height: h, data }
    }

    #[test]
    fn fit_keeps_aspect_and_never_grows() {
        assert_eq!(fit((100, 50), (960, 720)), (100, 50));
        assert_eq!(fit((1920, 1080), (960, 720)), (960, 540));
        assert_eq!(fit((1000, 4000), (960, 720)), (180, 720));
        assert_eq!(fit((10000, 1), (960, 720)), (960, 1));
        assert_eq!(fit((0, 0), (960, 720)), (1, 1));
    }

    #[test]
    fn alpha_helpers() {
        let mut d = vec![10, 20, 30, 0, 40, 50, 60, 0];
        fix_alpha(&mut d);
        assert_eq!(d, [10, 20, 30, 255, 40, 50, 60, 255]);
        let mut d = vec![10, 20, 30, 0, 40, 50, 60, 1];
        fix_alpha(&mut d);
        assert_eq!(d[3], 0, "some alpha set: left alone");

        let mut d = vec![200, 100, 0, 128, 9, 9, 9, 0, 1, 2, 3, 255];
        premultiply(&mut d);
        assert_eq!(d, [100, 50, 0, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
        unpremultiply(&mut d);
        assert_eq!(d, [199, 100, 0, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }

    /// A header of `size` bytes; at least 40 are written so the fields fit.
    fn dib_header(size: u32, bits: u16, compression: u32, clr_used: u32) -> Vec<u8> {
        let mut d = vec![0u8; size.max(40) as usize];
        d[0..4].copy_from_slice(&size.to_le_bytes());
        d[14..16].copy_from_slice(&bits.to_le_bytes());
        d[16..20].copy_from_slice(&compression.to_le_bytes());
        d[32..36].copy_from_slice(&clr_used.to_le_bytes());
        d
    }

    #[test]
    fn bmp_file_offsets() {
        let off = |d: &[u8]| {
            let f = bmp_file(d).unwrap();
            assert_eq!(&f[..2], b"BM");
            assert_eq!(u32::from_le_bytes(f[2..6].try_into().unwrap()) as usize, f.len());
            u32::from_le_bytes(f[10..14].try_into().unwrap())
        };
        let with_pixels = |mut d: Vec<u8>, n: usize| {
            d.resize(d.len() + n, 0);
            d
        };
        assert_eq!(off(&with_pixels(dib_header(40, 32, 0, 0), 16)), 54);
        assert_eq!(off(&with_pixels(dib_header(40, 32, 3, 0), 28)), 66); // three masks
        assert_eq!(off(&with_pixels(dib_header(124, 32, 3, 0), 16)), 138); // V5: masks inside
        assert_eq!(off(&with_pixels(dib_header(40, 8, 0, 0), 1024 + 4)), 54 + 1024);
        assert_eq!(off(&with_pixels(dib_header(40, 4, 0, 3), 12 + 4)), 54 + 12);
        assert_eq!(off(&with_pixels(dib_header(40, 24, 0, 2), 8 + 4)), 54 + 8);
        assert!(bmp_file(&dib_header(12, 24, 0, 0)).is_none());
        assert!(bmp_file(&[0; 10]).is_none());
        // Palette claimed but missing.
        assert!(bmp_file(&dib_header(40, 8, 0, 0)).is_none());
    }

    #[test]
    fn dib_is_24_bit_bottom_up_over_white() {
        let px = Pixels { width: 2, height: 2, data: vec![1, 2, 3, 255, 0, 0, 0, 0, 10, 20, 30, 255, 0, 0, 255, 128] };
        let d = to_dib(&px);
        assert_eq!(d.len(), 40 + 2 * 8);
        assert_eq!(i32::from_le_bytes(d[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes([d[14], d[15]]), 24);
        // First row stored is the bottom one.
        assert_eq!(&d[40..48], &[10, 20, 30, 127, 127, 255, 0, 0]);
        assert_eq!(&d[48..56], &[1, 2, 3, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn png_round_trip_with_and_without_alpha() {
        let px = checker(5, 3);
        let png = encode_png(&px).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let back = decode(&png).unwrap();
        assert_eq!((back.width, back.height), (5, 3));
        assert_eq!(back.data, px.data);

        let opaque = Pixels { width: 2, height: 1, data: vec![1, 2, 3, 255, 4, 5, 6, 255] };
        let back = decode(&encode_png(&opaque).unwrap()).unwrap();
        assert_eq!(back.data, opaque.data);
    }

    #[test]
    fn dib_round_trip_through_wic() {
        let px = Pixels { width: 3, height: 2, data: [[9u8, 8, 7, 255]; 6].concat() };
        let back = decode_dib(&to_dib(&px)).unwrap();
        assert_eq!((back.width, back.height), (3, 2));
        assert_eq!(back.data, px.data);
        // 32-bit BI_RGB, top-down: alpha bytes are ignored and come back opaque.
        let mut d = dib_header(40, 32, 0, 0);
        d[4..8].copy_from_slice(&1i32.to_le_bytes());
        d[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        d[12..14].copy_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&[50, 60, 70, 0]);
        assert_eq!(decode_dib(&d).unwrap().data, [50, 60, 70, 255]);
    }

    #[test]
    fn scale_and_thumbnail() {
        let px = Pixels { width: 4, height: 2, data: [[100u8, 150, 200, 255]; 8].concat() };
        let s = scale(&px, 2, 1).unwrap();
        assert_eq!((s.width, s.height), (2, 1));
        assert_eq!(s.data, [100, 150, 200, 255, 100, 150, 200, 255]);

        assert!(thumbnail(&px).unwrap().is_none());
        let big = Pixels { width: 1920, height: 10, data: vec![255; 1920 * 10 * 4] };
        let t = decode(&thumbnail(&big).unwrap().unwrap()).unwrap();
        assert_eq!((t.width, t.height), (960, 5));
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(decode(b"not an image").is_err());
        assert!(decode(&[]).is_err());
    }
}
