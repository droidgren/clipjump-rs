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

/// A global hotkey such as "Ctrl+Shift+A" (the `[hotkeys]` settings): one or
/// more modifiers and one key. It must have Ctrl, Alt or Win, so it never
/// takes over plain typing (Shift+A is a capital A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    /// `MOD_*` bits as `RegisterHotKey` takes them.
    pub mods: u32,
    pub vk: u32,
}

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

/// Modifier names in the order a hotkey is written.
const MODIFIERS: [(u32, &str); 4] = [(MOD_CONTROL, "Ctrl"), (MOD_ALT, "Alt"), (MOD_SHIFT, "Shift"), (MOD_WIN, "Win")];

impl Hotkey {
    /// Parses "Ctrl+Shift+A"; "" means no hotkey (Ok(None)). Case, spaces and
    /// the order of the modifiers don't matter. Errors read as the end of a
    /// sentence about the setting.
    pub fn parse(s: &str) -> Result<Option<Hotkey>, String> {
        if s.trim().is_empty() {
            return Ok(None);
        }
        let usage = || "must be modifiers and one key, such as \"Ctrl+Shift+A\", or \"\" for none".to_string();
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last().ok_or_else(usage)?;
        let bits = modifier_bits(mods).ok_or_else(usage)?;
        if bits & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
            return Err("must have Ctrl, Alt or Win in it, such as \"Ctrl+Shift+A\"".into());
        }
        let vk = vk_from_name(key).ok_or_else(|| format!("must end in {KEY_NAMES_HINT}"))?;
        Ok(Some(Hotkey { mods: bits, vk }))
    }

    /// True for Ctrl and `vk` without other modifiers.
    pub fn is_ctrl_plus(self, vk: u32) -> bool {
        self.mods == MOD_CONTROL && self.vk == vk
    }

    /// True for Win and `vk` without other modifiers.
    pub fn is_win_plus(self, vk: u32) -> bool {
        self.mods == MOD_WIN && self.vk == vk
    }
}

impl std::fmt::Display for Hotkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (bit, name) in MODIFIERS {
            if self.mods & bit != 0 {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(&name_from_vk(self.vk).unwrap_or_else(|| format!("0x{:02X}", self.vk)))
    }
}

/// The `MOD_*` bits of modifier names; None for an unknown or repeated one.
fn modifier_bits(names: &[&str]) -> Option<u32> {
    let mut bits = 0;
    for m in names {
        let bit = MODIFIERS
            .iter()
            .find(|(_, name)| name.eq_ignore_ascii_case(m))
            .map(|&(b, _)| b)
            .or_else(|| m.eq_ignore_ascii_case("control").then_some(MOD_CONTROL))?;
        if bits & bit != 0 {
            return None;
        }
        bits |= bit;
    }
    Some(bits)
}

/// Quick paste's modifiers, such as "Ctrl+Alt+Shift": held with a digit 1 to
/// 9, they paste that clip without paste mode. They need Ctrl or Alt. Ctrl+Alt
/// alone is AltGr on many layouts (AltGr+2 is @ on a Swedish keyboard), and
/// Win with a digit belongs to the taskbar, so neither is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers(pub u32);

impl Modifiers {
    /// Parses "Ctrl+Alt+Shift"; "" means none (Ok(None)). Errors read as the
    /// end of a sentence about the setting.
    pub fn parse(s: &str) -> Result<Option<Modifiers>, String> {
        if s.trim().is_empty() {
            return Ok(None);
        }
        let usage = || "must be modifiers only, such as \"Ctrl+Alt+Shift\" or \"Alt+Shift\", or \"\" for none";
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let bits = modifier_bits(&parts).ok_or_else(usage)?;
        if bits & MOD_WIN != 0 {
            return Err("can't have Win in it: Win and a digit are the taskbar's keys".into());
        }
        if bits & (MOD_CONTROL | MOD_ALT) == 0 {
            return Err("must have Ctrl or Alt in it, such as \"Ctrl+Alt+Shift\"".into());
        }
        if bits == MOD_CONTROL | MOD_ALT {
            return Err(
                "can't be Ctrl+Alt: that is AltGr on many keyboards, which types characters such as @ with digits"
                    .into(),
            );
        }
        Ok(Some(Modifiers(bits)))
    }

    /// These modifiers with `vk`.
    pub fn with(self, vk: u32) -> Hotkey {
        Hotkey { mods: self.0, vk }
    }
}

impl std::fmt::Display for Modifiers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = MODIFIERS.iter().filter(|(b, _)| self.0 & b != 0).map(|&(_, n)| n).collect();
        f.write_str(&names.join("+"))
    }
}

/// Quick paste's modifiers as the settings file writes them: "" for none.
pub fn modifiers_text(m: Option<Modifiers>) -> String {
    m.map(|m| m.to_string()).unwrap_or_default()
}

/// A hotkey as the settings file writes it: "" for none.
pub fn hotkey_text(h: Option<Hotkey>) -> String {
    h.map(|h| h.to_string()).unwrap_or_default()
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
    fn hotkeys() {
        let h = |s| Hotkey::parse(s);
        assert_eq!(h(""), Ok(None));
        assert_eq!(h("  "), Ok(None));
        assert_eq!(h("Ctrl+Shift+A"), Ok(Some(Hotkey { mods: MOD_CONTROL | MOD_SHIFT, vk: 0x41 })));
        assert_eq!(h(" shift + control + a "), Ok(Some(Hotkey { mods: MOD_CONTROL | MOD_SHIFT, vk: 0x41 })));
        assert_eq!(h("Win+Alt+F9").unwrap().unwrap().to_string(), "Alt+Win+F9");
        assert_eq!(h("Shift+ctrl+a").unwrap().unwrap().to_string(), "Ctrl+Shift+A");
        assert_eq!(hotkey_text(None), "");
        assert_eq!(hotkey_text(h("alt+1").unwrap()), "Alt+1");
        for bad in ["A", "Shift+A", "Ctrl+Ctrl+A", "Ctrl+", "Hyper+A", "Ctrl+Shift", "Ctrl+;"] {
            assert!(h(bad).is_err(), "{bad}");
        }
        assert!(h("Shift+F5").unwrap_err().contains("Ctrl, Alt or Win"));
        assert!(h("Ctrl+B").unwrap().unwrap().is_ctrl_plus(0x42));
        assert!(!h("Ctrl+Shift+B").unwrap().unwrap().is_ctrl_plus(0x42));
    }

    #[test]
    fn quick_paste_modifiers() {
        let m = |s| Modifiers::parse(s);
        assert_eq!(m(""), Ok(None));
        assert_eq!(m("Ctrl+Alt+Shift"), Ok(Some(Modifiers(MOD_CONTROL | MOD_ALT | MOD_SHIFT))));
        assert_eq!(m(" shift + alt "), Ok(Some(Modifiers(MOD_ALT | MOD_SHIFT))));
        assert_eq!(m("shift+control").unwrap().unwrap().to_string(), "Ctrl+Shift");
        assert_eq!(m("Alt").unwrap().unwrap().to_string(), "Alt");
        assert_eq!(modifiers_text(m("alt+ctrl+shift").unwrap()), "Ctrl+Alt+Shift");
        assert_eq!(modifiers_text(None), "");
        assert!(m("Ctrl+Alt").unwrap_err().contains("AltGr"));
        assert!(m("alt + CTRL").unwrap_err().contains("AltGr"));
        assert!(m("Win+Alt").unwrap_err().contains("taskbar"));
        assert!(m("Shift").unwrap_err().contains("Ctrl or Alt"));
        for bad in ["Ctrl+1", "Ctrl+Ctrl", "Ctrl+", "Hyper"] {
            assert!(m(bad).is_err(), "{bad}");
        }
        let h = m("Alt+Shift").unwrap().unwrap().with(0x33);
        assert_eq!(h.to_string(), "Alt+Shift+3");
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
