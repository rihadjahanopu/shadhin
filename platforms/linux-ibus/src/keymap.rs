//! X11 keysym (`keyval`) and GDK/IBus modifier state -> `bangla_core::KeyEvent`.

use bangla_core::{KeyCode, KeyEvent, Modifiers};

/// IBus marks key-release events with bit 30 (`IBUS_RELEASE_MASK`).
pub const IBUS_RELEASE_MASK: u32 = 1 << 30;
pub const IBUS_SHIFT_MASK: u32 = 1 << 0;
pub const IBUS_LOCK_MASK: u32 = 1 << 1;
pub const IBUS_CONTROL_MASK: u32 = 1 << 2;
pub const IBUS_MOD1_MASK: u32 = 1 << 3;
pub const IBUS_SUPER_MASK: u32 = 1 << 26;

pub const XK_BACKSPACE: u32 = 0xFF08;
pub const XK_TAB: u32 = 0xFF09;
pub const XK_RETURN: u32 = 0xFF0D;
pub const XK_ESCAPE: u32 = 0xFF1B;
pub const XK_HOME: u32 = 0xFF50;
pub const XK_LEFT: u32 = 0xFF51;
pub const XK_UP: u32 = 0xFF52;
pub const XK_RIGHT: u32 = 0xFF53;
pub const XK_DOWN: u32 = 0xFF54;
pub const XK_PAGE_UP: u32 = 0xFF55;
pub const XK_PAGE_DOWN: u32 = 0xFF56;
pub const XK_KP_ENTER: u32 = 0xFF8D;
pub const XK_KP_SPACE: u32 = 0xFF80;
pub const XK_ISO_LEFT_TAB: u32 = 0xFE20;
pub const XK_SPACE: u32 = 0x0020;

/// Converts IBus `(keyval, state)` into a normalized `bangla_core::KeyEvent`.
///
/// Returns `None` for non-ASCII navigation/function keys that have no binding
/// in `bangla-core` (e.g., modifier-only keys, F1-F12, PageUp outside composition).
pub fn translate_ibus_key(keyval: u32, state: u32) -> Option<KeyEvent> {
    let is_press = (state & IBUS_RELEASE_MASK) == 0;
    let modifiers = translate_modifiers(state);

    let (code, ascii) = match keyval {
        XK_BACKSPACE => (KeyCode::Backspace, 0),
        XK_RETURN | XK_KP_ENTER => (KeyCode::Enter, b'\r'),
        XK_ESCAPE => (KeyCode::Escape, 0x1B),
        XK_TAB | XK_ISO_LEFT_TAB => (KeyCode::Tab, b'\t'),
        XK_SPACE | XK_KP_SPACE => (KeyCode::Space, b' '),
        XK_UP => (KeyCode::Up, 0),
        XK_DOWN => (KeyCode::Down, 0),
        XK_LEFT => (KeyCode::Left, 0),
        XK_RIGHT => (KeyCode::Right, 0),
        XK_PAGE_UP => (KeyCode::PageUp, 0),
        XK_PAGE_DOWN => (KeyCode::PageDown, 0),
        0xFFBE..=0xFFC9 => (KeyCode::Function, (keyval - 0xFFBE + 1) as u8),
        0xFFB0..=0xFFB9 => {
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: b'0' + (keyval - 0xFFB0) as u8,
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        0xFFAA..=0xFFAF => {
            let ch = match keyval {
                0xFFAA => b'*',
                0xFFAB => b'+',
                0xFFAC => b',',
                0xFFAD => b'-',
                0xFFAE => b'.',
                _ => b'/',
            };
            return Some(KeyEvent {
                code: KeyCode::Char,
                ascii: ch,
                modifiers: modifiers | Modifiers::KEYPAD,
                is_press,
            });
        }
        0x0021..=0x007E => (KeyCode::Char, keyval as u8),
        _ => return None,
    };

    Some(KeyEvent {
        code,
        ascii,
        modifiers,
        is_press,
    })
}

pub fn translate_modifiers(state: u32) -> Modifiers {
    let mut mods = Modifiers::empty();
    if (state & IBUS_SHIFT_MASK) != 0 {
        mods |= Modifiers::SHIFT;
    }
    if (state & IBUS_CONTROL_MASK) != 0 {
        mods |= Modifiers::CTRL;
    }
    if (state & IBUS_MOD1_MASK) != 0 {
        mods |= Modifiers::ALT;
    }
    if (state & IBUS_SUPER_MASK) != 0 {
        mods |= Modifiers::SUPER;
    }
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ascii_and_release_flag() {
        let press = translate_ibus_key(b'k' as u32, 0).expect("mapped");
        assert_eq!(press.code, KeyCode::Char);
        assert_eq!(press.ascii, b'k');
        assert!(press.is_press);

        let release = translate_ibus_key(b'k' as u32, IBUS_RELEASE_MASK).expect("mapped");
        assert!(!release.is_press);
    }

    #[test]
    fn maps_navigation_and_modifiers() {
        let ev = translate_ibus_key(b'1' as u32, IBUS_MOD1_MASK | IBUS_SHIFT_MASK).unwrap();
        assert_eq!(ev.code, KeyCode::Char);
        assert_eq!(ev.ascii, b'1');
        assert!(ev.modifiers.contains(Modifiers::ALT));
        assert!(ev.modifiers.contains(Modifiers::SHIFT));
        assert!(!ev.modifiers.contains(Modifiers::CTRL));

        assert_eq!(translate_ibus_key(XK_DOWN, 0).unwrap().code, KeyCode::Down);
        assert_eq!(
            translate_ibus_key(XK_RETURN, 0).unwrap().code,
            KeyCode::Enter
        );
        assert_eq!(
            translate_ibus_key(XK_SPACE, 0).unwrap().code,
            KeyCode::Space
        );
        let f1 = translate_ibus_key(0xFFBE, 0).unwrap();
        assert_eq!(f1.code, KeyCode::Function);
        assert_eq!(f1.ascii, 1);
        let f12 = translate_ibus_key(0xFFC9, 0).unwrap();
        assert_eq!(f12.code, KeyCode::Function);
        assert_eq!(f12.ascii, 12);

        let kp_dot = translate_ibus_key(0xFFAE, 0).unwrap();
        assert_eq!(kp_dot.code, KeyCode::Char);
        assert_eq!(kp_dot.ascii, b'.');
        assert!(kp_dot.modifiers.contains(Modifiers::KEYPAD));

        let kp_5 = translate_ibus_key(0xFFB5, 0).unwrap();
        assert_eq!(kp_5.ascii, b'5');
        assert!(kp_5.modifiers.contains(Modifiers::KEYPAD));
    }
}
