//! Sending Ctrl+V (or Ctrl+C, Ctrl+X) to the focused app (PLAN.md §4).
//!
//! The keys are tagged with `hook::INJECT_TAG` so our own hook lets them
//! through. Shift, Alt and Win still held are released first, so the app gets
//! a clean Ctrl+V and not, say, Ctrl+Shift+V ("paste as plain text" in some
//! apps). They are not pressed again afterwards: a modifier left stuck down is
//! worse than one the user has to press again.
//!
//! Multi-paste (Enter in paste mode) pastes while the user still holds Ctrl.
//! Then only V is sent: an injected Ctrl key-up would leave Ctrl up for every
//! program although it is held, and paste mode would close.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_RMENU, VK_RSHIFT, VK_RWIN,
};

use crate::hook::INJECT_TAG;
use crate::pastemode::VK_V;

/// An unassigned key, pressed before releasing Alt or Win so that their
/// release alone doesn't open the menu bar or the Start menu.
const VK_MASK: u16 = 0xE8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub vk: u16,
    pub up: bool,
    pub extended: bool,
}

/// The key events for Ctrl and `key` (V to paste), given which of
/// Shift/Alt/Win (in the order LShift, RShift, LAlt, RAlt, LWin, RWin) are
/// down. `ctrl_down`: Ctrl is held by the user, so it isn't pressed or
/// released.
pub fn key_sequence(key: u16, held: [bool; 6], ctrl_down: bool) -> Vec<KeyEvent> {
    const MODS: [(u16, bool); 6] = [
        (VK_LSHIFT.0, false),
        (VK_RSHIFT.0, false),
        (VK_LMENU.0, false),
        (VK_RMENU.0, true),
        (VK_LWIN.0, true),
        (VK_RWIN.0, true),
    ];
    let mut v = Vec::with_capacity(16);
    // Alt and Win are at index 2..6.
    if held[2..].iter().any(|&h| h) {
        v.push(KeyEvent { vk: VK_MASK, up: false, extended: false });
        v.push(KeyEvent { vk: VK_MASK, up: true, extended: false });
    }
    for (&(vk, extended), &h) in MODS.iter().zip(&held) {
        if h {
            v.push(KeyEvent { vk, up: true, extended });
        }
    }
    let ctrl = VK_LCONTROL.0;
    let key_v = key;
    if !ctrl_down {
        v.push(KeyEvent { vk: ctrl, up: false, extended: false });
    }
    v.push(KeyEvent { vk: key_v, up: false, extended: false });
    v.push(KeyEvent { vk: key_v, up: true, extended: false });
    if !ctrl_down {
        v.push(KeyEvent { vk: ctrl, up: true, extended: false });
    }
    v
}

/// Sends Ctrl+V to the foreground window. `ctrl_down`: see `key_sequence`.
pub fn send_ctrl_v(ctrl_down: bool) -> Result<(), String> {
    send_ctrl(VK_V as u16, ctrl_down)
}

/// Sends Ctrl and `key` (C to copy, X to cut) to the foreground window.
pub fn send_ctrl(key: u16, ctrl_down: bool) -> Result<(), String> {
    let held = [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN]
        .map(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0);
    let inputs: Vec<INPUT> = key_sequence(key, held, ctrl_down)
        .into_iter()
        .map(|k| {
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if k.up {
                flags |= KEYEVENTF_KEYUP;
            }
            if k.extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(k.vk),
                        wScan: unsafe { MapVirtualKeyW(k.vk as u32, MAPVK_VK_TO_VSC) } as u16,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: INJECT_TAG,
                    },
                },
            }
        })
        .collect();
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(format!("SendInput sent {sent} of {} key events: {}", inputs.len(), windows::core::Error::from_thread()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paste_sequence(held: [bool; 6], ctrl_down: bool) -> Vec<KeyEvent> {
        key_sequence(VK_V as u16, held, ctrl_down)
    }

    fn names(seq: &[KeyEvent]) -> Vec<String> {
        seq.iter().map(|k| format!("{:02X}{}", k.vk, if k.up { "^" } else { "v" })).collect()
    }

    #[test]
    fn plain_ctrl_v() {
        assert_eq!(names(&paste_sequence([false; 6], false)), ["A2v", "56v", "56^", "A2^"]);
    }

    #[test]
    fn win_c_becomes_ctrl_c_with_win_released() {
        let seq = key_sequence(0x43, [false, false, false, false, true, false], false);
        assert_eq!(names(&seq), ["E8v", "E8^", "5B^", "A2v", "43v", "43^", "A2^"]);
    }

    #[test]
    fn with_ctrl_held_only_v_is_sent() {
        assert_eq!(names(&paste_sequence([false; 6], true)), ["56v", "56^"]);
        assert_eq!(names(&paste_sequence([true, false, false, false, false, false], true)), ["A0^", "56v", "56^"]);
    }

    #[test]
    fn shift_is_released_without_mask() {
        let seq = paste_sequence([true, false, false, false, false, false], false);
        assert_eq!(names(&seq), ["A0^", "A2v", "56v", "56^", "A2^"]);
    }

    #[test]
    fn alt_and_win_are_masked_then_released() {
        let seq = paste_sequence([false, true, false, true, true, false], false);
        assert_eq!(names(&seq), ["E8v", "E8^", "A1^", "A5^", "5B^", "A2v", "56v", "56^", "A2^"]);
        assert!(seq.iter().find(|k| k.vk == VK_RMENU.0).unwrap().extended);
        assert!(seq.iter().find(|k| k.vk == VK_LWIN.0).unwrap().extended);
    }
}
