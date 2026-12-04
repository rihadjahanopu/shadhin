//! Linux evdev keycode & XKB modifier state -> `bangla_core::KeyEvent`.
//!
//! Used by `zwp_input_method_keyboard_grab_v2` where the compositor delivers
//! raw Linux evdev keycodes alongside depressed/latched/locked modifier masks.

use bangla_core::{KeyCode, KeyEvent, Modifiers};

/// Standard XKB modifier state mask bits for US-layout compositors.
pub const XKB_MOD_SHIFT: u32 = 1 << 0;
pub const XKB_MOD_CAPS: u32 = 1 << 1;
pub const XKB_MOD_CTRL: u32 = 1 << 2;
pub const XKB_MOD_ALT: u32 = 1 << 3;
pub const XKB_MOD_NUM: u32 = 1 << 4;
pub const XKB_MOD_SUPER: u32 = 1 << 6;

/// Maps `(mods_depressed, mods_latched, mods_locked)` to normalized `Modifiers`.
pub fn xkb_mods_to_modifiers(depressed: u32, latched: u32, _locked: u32) -> Modifiers {
    let active = depressed | latched;
    let mut mods = Modifiers::empty();
    if (active & XKB_MOD_SHIFT) != 0 {
        mods |= Modifiers::SHIFT;
    }
    if (active & XKB_MOD_CTRL) != 0 {
        mods |= Modifiers::CTRL;
    }
    if (active & XKB_MOD_ALT) != 0 {
        mods |= Modifiers::ALT;
    }
    if (active & XKB_MOD_SUPER) != 0 {
        mods |= Modifiers::SUPER;
    }
    mods
}

/// Converts a Linux evdev keycode (`KEY_*` from `<linux/input-event-codes.h>`)
/// and active modifier masks into a normalized `KeyEvent`.
///
/// Returns `None` for modifier-only keys or unmapped function keys so they can
/// be forwarded directly through `zwp_virtual_keyboard_v1`.
pub fn evdev_to_key_event(
    evdev_key: u32,
    mods_depressed: u32,
    mods_latched: u32,
    mods_locked: u32,
    is_press: bool,
) -> Option<KeyEvent> {
    let modifiers = xkb_mods_to_modifiers(mods_depressed, mods_latched, mods_locked);
    let shift = modifiers.contains(Modifiers::SHIFT);
    let caps = (mods_locked & XKB_MOD_CAPS) != 0;
    let num_lock = (mods_locked & XKB_MOD_NUM) != 0;
    let alpha_upper = shift ^ caps;

    let (code, ascii) = match evdev_key {
        1 => (KeyCode::Escape, 0x1B),
        14 => (KeyCode::Backspace, 0),
        15 => (KeyCode::Tab, b'\t'),
        28 | 96 => (KeyCode::Enter, b'\r'), // KEY_ENTER | KEY_KPENTER
        57 => (KeyCode::Space, b' '),
        103 => (KeyCode::Up, 0),
        104 => (KeyCode::PageUp, 0),
        105 => (KeyCode::Left, 0),
        106 => (KeyCode::Right, 0),
        108 => (KeyCode::Down, 0),
        109 => (KeyCode::PageDown, 0),
        59..=68 => (KeyCode::Function, (evdev_key - 58) as u8), // KEY_F1..KEY_F10
        87 => (KeyCode::Function, 11),                          // KEY_F11
        88 => (KeyCode::Function, 12),                          // KEY_F12

        // Top number / symbol row
        2 => (KeyCode::Char, if shift { b'!' } else { b'1' }),
        3 => (KeyCode::Char, if shift { b'@' } else { b'2' }),
        4 => (KeyCode::Char, if shift { b'#' } else { b'3' }),
        5 => (KeyCode::Char, if shift { b'$' } else { b'4' }),
        6 => (KeyCode::Char, if shift { b'%' } else { b'5' }),
        7 => (KeyCode::Char, if shift { b'^' } else { b'6' }),
        8 => (KeyCode::Char, if shift { b'&' } else { b'7' }),
        9 => (KeyCode::Char, if shift { b'*' } else { b'8' }),
        10 => (KeyCode::Char, if shift { b'(' } else { b'9' }),
        11 => (KeyCode::Char, if shift { b')' } else { b'0' }),
        12 => (KeyCode::Char, if shift { b'_' } else { b'-' }),
        13 => (KeyCode::Char, if shift { b'+' } else { b'=' }),

        // QWERTY row
        16 => (KeyCode::Char, letter(b'q', alpha_upper)),
        17 => (KeyCode::Char, letter(b'w', alpha_upper)),
        18 => (KeyCode::Char, letter(b'e', alpha_upper)),
        19 => (KeyCode::Char, letter(b'r', alpha_upper)),
        20 => (KeyCode::Char, letter(b't', alpha_upper)),
        21 => (KeyCode::Char, letter(b'y', alpha_upper)),
        22 => (KeyCode::Char, letter(b'u', alpha_upper)),
        23 => (KeyCode::Char, letter(b'i', alpha_upper)),
        24 => (KeyCode::Char, letter(b'o', alpha_upper)),
        25 => (KeyCode::Char, letter(b'p', alpha_upper)),
        26 => (KeyCode::Char, if shift { b'{' } else { b'[' }),
        27 => (KeyCode::Char, if shift { b'}' } else { b']' }),

        // ASDF row
        30 => (KeyCode::Char, letter(b'a', alpha_upper)),
        31 => (KeyCode::Char, letter(b's', alpha_upper)),
        32 => (KeyCode::Char, letter(b'd', alpha_upper)),
        33 => (KeyCode::Char, letter(b'f', alpha_upper)),
        34 => (KeyCode::Char, letter(b'g', alpha_upper)),
        35 => (KeyCode::Char, letter(b'h', alpha_upper)),
        36 => (KeyCode::Char, letter(b'j', alpha_upper)),
        37 => (KeyCode::Char, letter(b'k', alpha_upper)),
        38 => (KeyCode::Char, letter(b'l', alpha_upper)),
        39 => (KeyCode::Char, if shift { b':' } else { b';' }),
        40 => (KeyCode::Char, if shift { b'"' } else { b'\'' }),
        41 => (KeyCode::Char, if shift { b'~' } else { b'`' }),
        43 => (KeyCode::Char, if shift { b'|' } else { b'\\' }),

        // ZXCV row
        44 => (KeyCode::Char, letter(b'z', alpha_upper)),
        45 => (KeyCode::Char, letter(b'x', alpha_upper)),
        46 => (KeyCode::Char, letter(b'c', alpha_upper)),
        47 => (KeyCode::Char, letter(b'v', alpha_upper)),
        48 => (KeyCode::Char, letter(b'b', alpha_upper)),
        49 => (KeyCode::Char, letter(b'n', alpha_upper)),
        50 => (KeyCode::Char, letter(b'm', alpha_upper)),
        51 => (KeyCode::Char, if shift { b'<' } else { b',' }),
        52 => (KeyCode::Char, if shift { b'>' } else { b'.' }),
        53 => (KeyCode::Char, if shift { b'?' } else { b'/' }),

        // Numpad operators & NumLock-gated digits/decimal
        55 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'*',
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        74 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'-',
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        78 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'+',
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        98 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'/',
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        71..=73 | 75..=77 | 79..=83 if num_lock => {
            let ascii = match evdev_key {
                71 => b'7',
                72 => b'8',
                73 => b'9',
                75 => b'4',
                76 => b'5',
                77 => b'6',
                79 => b'1',
                80 => b'2',
                81 => b'3',
                82 => b'0',
                _ => b'.',
            };
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii,
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }

        _ => return None,
    };

    Some(KeyEvent {
        code,
        ascii,
        modifiers,
        is_press,
    })
}

const fn letter(lower: u8, upper: bool) -> u8 {
    if upper {
        lower - 32
    } else {
        lower
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_shift_and_uppercase_phonetic_chars() {
        let ev = evdev_to_key_event(24, XKB_MOD_SHIFT, 0, 0, true).unwrap(); // 'O'
        assert_eq!(ev.code, KeyCode::Char);
        assert_eq!(ev.ascii, b'O');
        assert!(ev.modifiers.contains(Modifiers::SHIFT));

        let caret = evdev_to_key_event(7, XKB_MOD_SHIFT, 0, 0, true).unwrap(); // '^'
        assert_eq!(caret.ascii, b'^');
    }

    #[test]
    fn unmapped_modifier_key_returns_none() {
        assert!(evdev_to_key_event(42, 0, 0, 0, true).is_none()); // KEY_LEFTSHIFT
        assert!(evdev_to_key_event(29, 0, 0, 0, true).is_none()); // KEY_LEFTCTRL
        let f12 = evdev_to_key_event(88, 0, 0, 0, true).unwrap();
        assert_eq!(f12.code, KeyCode::Function);
        assert_eq!(f12.ascii, 12);

        assert!(evdev_to_key_event(83, 0, 0, 0, true).is_none()); // KEY_KPDOT without NumLock
        let kp_dot = evdev_to_key_event(83, 0, 0, XKB_MOD_NUM, true).unwrap();
        assert_eq!(kp_dot.ascii, b'.');
        assert!(kp_dot.modifiers.contains(Modifiers::KEYPAD));
    }
}
