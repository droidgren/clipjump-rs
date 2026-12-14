//! UTF-16 helpers for Win32 calls.

/// NUL-terminated UTF-16.
pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copies `s` into a fixed-size buffer such as `NOTIFYICONDATAW::szTip`,
/// truncating if needed (never splitting a surrogate pair) and always NUL-terminating.
pub fn copy_to_buf(dst: &mut [u16], s: &str) {
    if dst.is_empty() {
        return;
    }
    let max = dst.len() - 1;
    let mut n = 0;
    for ch in s.chars() {
        let mut tmp = [0u16; 2];
        let enc = ch.encode_utf16(&mut tmp);
        if n + enc.len() > max {
            break;
        }
        dst[n..n + enc.len()].copy_from_slice(enc);
        n += enc.len();
    }
    dst[n] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_is_nul_terminated() {
        assert_eq!(to_wide("ab"), vec![b'a' as u16, b'b' as u16, 0]);
    }

    #[test]
    fn copy_truncates_without_splitting_pairs() {
        let mut buf = [0xFFFFu16; 4];
        copy_to_buf(&mut buf, "ab\u{1F600}");
        // "ab" + an emoji needs 4 units + NUL; only "ab" fits.
        assert_eq!(buf, [b'a' as u16, b'b' as u16, 0, 0xFFFF]);
        let mut buf = [0xFFFFu16; 5];
        copy_to_buf(&mut buf, "ab\u{1F600}");
        assert_eq!(&buf[..2], &[b'a' as u16, b'b' as u16]);
        assert_eq!(buf[4], 0);
    }
}
