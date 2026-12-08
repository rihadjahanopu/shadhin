//! Virtual-key translation, UTF-16 offset math, and TSF CLSID/GUID definitions.
//!
//! Compiled unconditionally on all platforms so keymap, UTF-16 surrogate-pair
//! cursor math, and registry key formatting can be unit-tested on Linux.

use bangla_core::{KeyCode, KeyEvent, Modifiers};

/// Win32 Virtual-Key codes used by `ITfKeyEventSink`.
pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12; // Alt
pub const VK_CAPITAL: u32 = 0x14;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_SPACE: u32 = 0x20;
pub const VK_PRIOR: u32 = 0x21; // PageUp
pub const VK_NEXT: u32 = 0x22; // PageDown
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;

pub const VK_OEM_1: u32 = 0xBA; // ';:'
pub const VK_OEM_PLUS: u32 = 0xBB; // '=+'
pub const VK_OEM_COMMA: u32 = 0xBC; // ',<'
pub const VK_OEM_MINUS: u32 = 0xBD; // '-_'
pub const VK_OEM_PERIOD: u32 = 0xBE; // '.>'
pub const VK_OEM_2: u32 = 0xBF; // '/?'
pub const VK_OEM_3: u32 = 0xC0; // '`~'
pub const VK_OEM_4: u32 = 0xDB; // '[{'
pub const VK_OEM_5: u32 = 0xDC; // '\|'
pub const VK_OEM_6: u32 = 0xDD; // ']}'
pub const VK_OEM_7: u32 = 0xDE; // ''"'

/// COM CLSID for Bangla IME Text Service (`{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}`).
pub const CLSID_BANGLA_TIP_BYTES: (u32, u16, u16, [u8; 8]) = (
    0xA3B7_E840,
    0x6D4B,
    0x4E91,
    [0x9A, 0x2D, 0x5F, 0x1B, 0x0C, 0x8D, 0x4E, 0x10],
);

/// Profile GUID for Bangla Phonetic (`bn-BD` / `LANGID 0x0845`).
pub const GUID_BANGLA_PROFILE_PHONETIC_BYTES: (u32, u16, u16, [u8; 8]) = (
    0xA3B7_E841,
    0x6D4B,
    0x4E91,
    [0x9A, 0x2D, 0x5F, 0x1B, 0x0C, 0x8D, 0x4E, 0x11],
);

/// Display attribute GUID for underlined Bengali composition preedit.
pub const GUID_BANGLA_DISPLAY_ATTR_BYTES: (u32, u16, u16, [u8; 8]) = (
    0xA3B7_E842,
    0x6D4B,
    0x4E91,
    [0x9A, 0x2D, 0x5F, 0x1B, 0x0C, 0x8D, 0x4E, 0x12],
);

/// Bangladesh Bengali (`bn-BD`) Windows LANGID.
pub const LANGID_BN_BD: u16 = 0x0845;

/// Indian Bengali (`bn-IN`) Windows LANGID.
pub const LANGID_BN_IN: u16 = 0x0445;

/// Formats the canonical Windows registry CLSID path.
pub fn clsid_registry_path() -> String {
    format_guid(CLSID_BANGLA_TIP_BYTES)
}

pub fn format_guid(g: (u32, u16, u16, [u8; 8])) -> String {
    let (d1, d2, d3, d4) = g;
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        d1, d2, d3, d4[0], d4[1], d4[2], d4[3], d4[4], d4[5], d4[6], d4[7]
    )
}

/// Converts a Win32 Virtual-Key code and modifier snapshot into a normalized `KeyEvent`.
pub fn vk_to_key_event(
    vk: u32,
    shift: bool,
    ctrl: bool,
    alt: bool,
    win: bool,
    caps_lock: bool,
    is_press: bool,
) -> Option<KeyEvent> {
    let mut modifiers = Modifiers::empty();
    if shift {
        modifiers |= Modifiers::SHIFT;
    }
    if ctrl {
        modifiers |= Modifiers::CTRL;
    }
    if alt {
        modifiers |= Modifiers::ALT;
    }
    if win {
        modifiers |= Modifiers::SUPER;
    }

    let alpha_upper = shift ^ caps_lock;
    let (code, ascii) = match vk {
        VK_BACK => (KeyCode::Backspace, 0),
        VK_TAB => (KeyCode::Tab, b'\t'),
        VK_RETURN => (KeyCode::Enter, b'\r'),
        VK_ESCAPE => (KeyCode::Escape, 0x1B),
        VK_SPACE => (KeyCode::Space, b' '),
        VK_PRIOR => (KeyCode::PageUp, 0),
        VK_NEXT => (KeyCode::PageDown, 0),
        VK_LEFT => (KeyCode::Left, 0),
        VK_UP => (KeyCode::Up, 0),
        VK_RIGHT => (KeyCode::Right, 0),
        VK_DOWN => (KeyCode::Down, 0),
        0x70..=0x7B => (KeyCode::Function, (vk - 0x70 + 1) as u8), // VK_F1..VK_F12
        0x60..=0x69 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'0' + (vk - 0x60) as u8,
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        0x6A..=0x6F => {
            let ch = match vk {
                0x6A => b'*',
                0x6B => b'+',
                0x6C => b',',
                0x6D => b'-',
                0x6E => b'.',
                _ => b'/',
            };
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: ch,
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        0x30..=0x39 => {
            let shifted = match vk {
                0x31 => b'!',
                0x32 => b'@',
                0x33 => b'#',
                0x34 => b'$',
                0x35 => b'%',
                0x36 => b'^',
                0x37 => b'&',
                0x38 => b'*',
                0x39 => b'(',
                _ => b')',
            };
            (KeyCode::Char, if shift { shifted } else { vk as u8 })
        }
        0x41..=0x5A => {
            let base = vk as u8;
            let ch = if alpha_upper { base } else { base + 32 };
            (KeyCode::Char, ch)
        }
        VK_OEM_1 => (KeyCode::Char, if shift { b':' } else { b';' }),
        VK_OEM_PLUS => (KeyCode::Char, if shift { b'+' } else { b'=' }),
        VK_OEM_COMMA => (KeyCode::Char, if shift { b'<' } else { b',' }),
        VK_OEM_MINUS => (KeyCode::Char, if shift { b'_' } else { b'-' }),
        VK_OEM_PERIOD => (KeyCode::Char, if shift { b'>' } else { b'.' }),
        VK_OEM_2 => (KeyCode::Char, if shift { b'?' } else { b'/' }),
        VK_OEM_3 => (KeyCode::Char, if shift { b'~' } else { b'`' }),
        VK_OEM_4 => (KeyCode::Char, if shift { b'{' } else { b'[' }),
        VK_OEM_5 => (KeyCode::Char, if shift { b'|' } else { b'\\' }),
        VK_OEM_6 => (KeyCode::Char, if shift { b'}' } else { b']' }),
        VK_OEM_7 => (KeyCode::Char, if shift { b'"' } else { b'\'' }),
        _ => return None,
    };

    Some(KeyEvent {
        code,
        ascii,
        modifiers,
        is_press,
    })
}

/// Encodes a UTF-8 Rust string as UTF-16 code units without a trailing NUL.
pub fn utf8_to_utf16_vec(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Returns the UTF-16 code unit offset corresponding to `char_idx` scalar positions,
/// accurately accounting for astral/supplementary surrogate pairs.
pub fn utf16_offset_for_char(s: &str, char_idx: usize) -> usize {
    s.chars().take(char_idx).map(char::len_utf16).sum()
}

/// Returns true for key combinations that should never be consumed when idle,
/// avoiding unnecessary synchronous edit session overhead on Win32/UWP shortcuts.
pub fn is_non_intercepted_modifier_combo(
    shift: bool,
    ctrl: bool,
    alt: bool,
    win: bool,
    is_composing: bool,
    vk: u32,
) -> bool {
    let _ = shift;
    if ctrl || win {
        return true;
    }
    if alt {
        // Only Alt+1..=9 while composing is handled for candidate selection.
        return !(is_composing && (0x31..=0x39).contains(&vk));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_vk_alphas_punctuation_and_modifiers() {
        let lower_k = vk_to_key_event(0x4B, false, false, false, false, false, true).unwrap();
        assert_eq!(lower_k.code, KeyCode::Char);
        assert_eq!(lower_k.ascii, b'k');

        let upper_o = vk_to_key_event(0x4F, true, false, false, false, false, true).unwrap();
        assert_eq!(upper_o.ascii, b'O');
        assert!(upper_o.modifiers.contains(Modifiers::SHIFT));

        let caret = vk_to_key_event(0x36, true, false, false, false, false, true).unwrap();
        assert_eq!(caret.ascii, b'^');

        let colon = vk_to_key_event(VK_OEM_1, true, false, false, false, false, true).unwrap();
        assert_eq!(colon.ascii, b':');

        let f12 = vk_to_key_event(0x7B, false, false, false, false, false, true).unwrap();
        assert_eq!(f12.code, KeyCode::Function);
        assert_eq!(f12.ascii, 12);

        let kp_dot = vk_to_key_event(0x6E, false, false, false, false, false, true).unwrap();
        assert_eq!(kp_dot.ascii, b'.');
        assert!(kp_dot.modifiers.contains(Modifiers::KEYPAD));

        let kp_7 = vk_to_key_event(0x67, false, false, false, false, false, true).unwrap();
        assert_eq!(kp_7.ascii, b'7');
        assert!(kp_7.modifiers.contains(Modifiers::KEYPAD));

        assert!(vk_to_key_event(VK_SHIFT, true, false, false, false, false, true).is_none());
    }

    #[test]
    fn utf16_surrogate_offset_math_is_exact() {
        let mixed = "অ😀ব"; // 1 UTF-16 unit + 2 UTF-16 units + 1 UTF-16 unit
        assert_eq!(utf16_offset_for_char(mixed, 0), 0);
        assert_eq!(utf16_offset_for_char(mixed, 1), 1);
        assert_eq!(utf16_offset_for_char(mixed, 2), 3);
        assert_eq!(utf16_offset_for_char(mixed, 3), 4);
        assert_eq!(utf8_to_utf16_vec("বাংলা").len(), 5);
    }

    #[test]
    fn formats_clsid_registry_guid_and_shortcut_filter() {
        assert_eq!(
            clsid_registry_path(),
            "{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}"
        );
        assert!(is_non_intercepted_modifier_combo(
            false, true, false, false, true, 0x43
        )); // Ctrl+C
        assert!(!is_non_intercepted_modifier_combo(
            false, false, true, false, true, 0x31
        )); // Alt+1 composing/standby
        assert!(is_non_intercepted_modifier_combo(
            false, false, true, false, false, 0x31
        )); // Alt+1 idle

        // Comma and F7+Shift key translation parity.
        let comma = vk_to_key_event(VK_OEM_COMMA, false, false, false, false, false, true).unwrap();
        assert_eq!(comma.ascii, b',');
        let dollar = vk_to_key_event(0x34, true, false, false, false, false, true).unwrap();
        assert_eq!(dollar.ascii, b'$');
        let shift_f7 = vk_to_key_event(0x76, true, false, false, false, false, true).unwrap();
        assert_eq!(shift_f7.code, KeyCode::Function);
        assert_eq!(shift_f7.ascii, 7);
        assert!(shift_f7.modifiers.contains(Modifiers::SHIFT));

        // Ctrl+Shift+E translation & multi-scalar flag emoji UTF-16 length check.
        let ctrl_shift_e = vk_to_key_event(0x45, true, true, false, false, false, true).unwrap();
        assert_eq!(ctrl_shift_e.code, KeyCode::Char);
        assert_eq!(ctrl_shift_e.ascii, b'E');
        assert_eq!(ctrl_shift_e.modifiers, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(utf8_to_utf16_vec("🇧🇩").len(), 4);
    }
}
