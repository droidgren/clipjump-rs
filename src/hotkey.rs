//! Readable key names, such as "Ctrl+V", to and from virtual-key codes (pure).
//!
//! Paste mode is held open by Ctrl (PLAN.md §1.2), so its trigger is always
//! Ctrl plus one key. Shift can't be part of it (Shift at release means
//! "pop"), and neither can Alt (Ctrl+Alt is AltGr on many layouts) or Win.

/// The key that, with Ctrl held, opens paste mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trigger {
    pub vk: u32,
}

impl Trigger {
    pub const DEFAULT: Trigger = Trigger { vk: 0x56 }; // V

    /// Parses "Ctrl+V". Case and spaces around `+` don't matter. Errors read
    /// as the end of a sentence about the trigger: "must be Ctrl and ...".
    pub fn parse(s: &str) -> Result<Trigger, String> {
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let usage = || "must be Ctrl and one key, such as \"Ctrl+V\"".to_string();
        let [modifier, key] = parts[..] else { return Err(usage()) };
        if !modifier.eq_ignore_ascii_case("ctrl") {
            return Err(usage());
        }
        let vk = vk_from_name(key).ok_or_else(|| format!("must end in {KEY_NAMES_HINT}"))?;
        Ok(Trigger { vk })
    }

    pub fn key_name(self) -> String {
        name_from_vk(self.vk).unwrap_or_else(|| format!("0x{:02X}", self.vk))
    }
}

impl std::fmt::Display for Trigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ctrl+{}", self.key_name())
    }
}

pub const KEY_NAMES_HINT: &str = "a letter, a digit, F1 to F24 or Insert";

const VK_INSERT: u32 = 0x2D;
const VK_F1: u32 = 0x70;

/// A letter, a digit, F1..F24 or Insert. Other keys are left out: their
/// codes depend on the keyboard layout (punctuation) or they have other jobs.
pub fn vk_from_name(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    match upper.as_bytes() {
        [c @ (b'A'..=b'Z' | b'0'..=b'9')] => Some(*c as u32),
        [b'F', digits @ ..] if !digits.is_empty() && digits.len() <= 2 && digits[0] != b'0' => {
            let n: u32 = std::str::from_utf8(digits).ok()?.parse().ok()?;
            (1..=24).contains(&n).then_some(VK_F1 + n - 1)
        }
        _ if upper == "INSERT" || upper == "INS" => Some(VK_INSERT),
        _ => None,
    }
}

pub fn name_from_vk(vk: u32) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        VK_INSERT => Some("Insert".into()),
        v if (VK_F1..VK_F1 + 24).contains(&v) => Some(format!("F{}", v - VK_F1 + 1)),
        _ => None,
    }
}

/// Every key `vk_from_name` accepts, in the order a list shows them.
pub fn all_keys() -> impl Iterator<Item = u32> {
    (0x41..=0x5A).chain(0x30..=0x39).chain(VK_F1..VK_F1 + 24).chain([VK_INSERT])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display() {
        assert_eq!(Trigger::parse("Ctrl+V"), Ok(Trigger::DEFAULT));
        assert_eq!(Trigger::parse(" ctrl + b "), Ok(Trigger { vk: 0x42 }));
        assert_eq!(Trigger::parse("CTRL+F12").unwrap().vk, 0x7B);
        assert_eq!(Trigger::parse("Ctrl+F24").unwrap().vk, 0x87);
        assert_eq!(Trigger::parse("Ctrl+0").unwrap().vk, 0x30);
        assert_eq!(Trigger::parse("Ctrl+Ins").unwrap().vk, 0x2D);
        assert_eq!(Trigger::parse("Ctrl+V").unwrap().to_string(), "Ctrl+V");
        assert_eq!(Trigger { vk: 0x7B }.to_string(), "Ctrl+F12");
        assert_eq!(Trigger { vk: 0x2D }.to_string(), "Ctrl+Insert");
    }

    #[test]
    fn parse_errors() {
        for bad in
            ["V", "Ctrl", "Ctrl+", "Shift+V", "Ctrl+Shift+V", "Alt+V", "Ctrl+F0", "Ctrl+F25", "Ctrl+F01", "Ctrl+;"]
        {
            assert!(Trigger::parse(bad).is_err(), "{bad}");
        }
        assert!(Trigger::parse("Ctrl+Space").unwrap_err().contains("must end in"));
    }

    #[test]
    fn names_round_trip() {
        let keys: Vec<u32> = all_keys().collect();
        assert_eq!(keys.len(), 26 + 10 + 24 + 1);
        for vk in keys {
            let name = name_from_vk(vk).unwrap();
            assert_eq!(vk_from_name(&name), Some(vk), "{name}");
        }
        assert_eq!(name_from_vk(0x10), None);
    }
}
