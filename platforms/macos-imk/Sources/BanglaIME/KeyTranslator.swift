import Cocoa
import BanglaCBridge

/// Translates `NSEvent` key presses into normalized `BanglaKeyEvent` structs
/// understood by `libbangla_ffi`.
enum KeyTranslator {
    // macOS virtual key codes from HIToolbox/Events.h
    private static let kVKReturn: UInt16 = 0x24
    private static let kVKTab: UInt16 = 0x30
    private static let kVKSpace: UInt16 = 0x31
    private static let kVKDelete: UInt16 = 0x33 // Backspace
    private static let kVKEscape: UInt16 = 0x35
    private static let kVKForwardDelete: UInt16 = 0x75
    private static let kVKEnterKeypad: UInt16 = 0x4C
    private static let kVKPageUp: UInt16 = 0x74
    private static let kVKPageDown: UInt16 = 0x79
    private static let kVKLeftArrow: UInt16 = 0x7B
    private static let kVKRightArrow: UInt16 = 0x7C
    private static let kVKDownArrow: UInt16 = 0x7D
    private static let kVKUpArrow: UInt16 = 0x7E
    private static let kVKF1: UInt16 = 0x7A
    private static let kVKF2: UInt16 = 0x78
    private static let kVKF3: UInt16 = 0x63
    private static let kVKF4: UInt16 = 0x76
    private static let kVKF5: UInt16 = 0x60
    private static let kVKF6: UInt16 = 0x61
    private static let kVKF7: UInt16 = 0x62
    private static let kVKF8: UInt16 = 0x64
    private static let kVKF9: UInt16 = 0x65
    private static let kVKF10: UInt16 = 0x6D
    private static let kVKF11: UInt16 = 0x67
    private static let kVKF12: UInt16 = 0x6F
    private static let kVKKeypadDecimal: UInt16 = 0x41

    private static func isKeypadKeyCode(_ keyCode: UInt16) -> Bool {
        switch keyCode {
        case 0x41, 0x43, 0x45, 0x47, 0x4B, 0x4E, 0x51, 0x52...0x59, 0x5B, 0x5C:
            return true
        default:
            return false
        }
    }

    static func isVoiceToggleHotkey(event: NSEvent) -> Bool {
        guard event.type == .keyDown else { return false }
        if event.keyCode == kVKF7
            && event.modifierFlags.intersection([.command, .control, .option, .shift]).isEmpty
        {
            return true
        }
        let text = (event.charactersIgnoringModifiers ?? "").lowercased()
        return text == "v"
            && event.modifierFlags.contains(.control)
            && event.modifierFlags.contains(.option)
            && !event.modifierFlags.contains(.command)
            && !event.modifierFlags.contains(.shift)
    }

    static func modifiers(from flags: NSEvent.ModifierFlags) -> UInt32 {
        var mask: UInt32 = 0
        if flags.contains(.shift) {
            mask |= UInt32(BANGLA_MOD_SHIFT.rawValue)
        }
        if flags.contains(.control) {
            mask |= UInt32(BANGLA_MOD_CTRL.rawValue)
        }
        if flags.contains(.option) {
            mask |= UInt32(BANGLA_MOD_ALT.rawValue)
        }
        if flags.contains(.command) {
            mask |= UInt32(BANGLA_MOD_SUPER.rawValue)
        }
        return mask
    }

    static func translate(event: NSEvent) -> BanglaKeyEvent? {
        guard event.type == .keyDown else {
            return nil
        }

        let mods = modifiers(from: event.modifierFlags)

        switch event.keyCode {
        case kVKDelete:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_BACKSPACE.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKReturn, kVKEnterKeypad:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_ENTER.rawValue),
                ascii: UInt8(ascii: "\r"),
                modifiers: mods,
                is_press: 1
            )
        case kVKTab:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_TAB.rawValue),
                ascii: UInt8(ascii: "\t"),
                modifiers: mods,
                is_press: 1
            )
        case kVKSpace:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_SPACE.rawValue),
                ascii: UInt8(ascii: " "),
                modifiers: mods,
                is_press: 1
            )
        case kVKEscape:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_ESCAPE.rawValue),
                ascii: 0x1B,
                modifiers: mods,
                is_press: 1
            )
        case kVKUpArrow:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_UP.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKDownArrow:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_DOWN.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKLeftArrow:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_LEFT.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKRightArrow:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_RIGHT.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKPageUp:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_PAGE_UP.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKPageDown:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_PAGE_DOWN.rawValue),
                ascii: 0,
                modifiers: mods,
                is_press: 1
            )
        case kVKForwardDelete:
            return nil
        case kVKF1:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 1, modifiers: mods, is_press: 1)
        case kVKF2:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 2, modifiers: mods, is_press: 1)
        case kVKF3:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 3, modifiers: mods, is_press: 1)
        case kVKF4:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 4, modifiers: mods, is_press: 1)
        case kVKF5:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 5, modifiers: mods, is_press: 1)
        case kVKF6:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 6, modifiers: mods, is_press: 1)
        case kVKF7:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 7, modifiers: mods, is_press: 1)
        case kVKF8:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 8, modifiers: mods, is_press: 1)
        case kVKF9:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 9, modifiers: mods, is_press: 1)
        case kVKF10:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 10, modifiers: mods, is_press: 1)
        case kVKF11:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 11, modifiers: mods, is_press: 1)
        case kVKF12:
            return BanglaKeyEvent(keyval: UInt32(BANGLA_KEY_FUNCTION.rawValue), ascii: 12, modifiers: mods, is_press: 1)
        case kVKKeypadDecimal:
            return BanglaKeyEvent(
                keyval: UInt32(BANGLA_KEY_CHAR.rawValue),
                ascii: UInt8(ascii: "."),
                modifiers: mods | UInt32(BANGLA_MOD_KEYPAD.rawValue),
                is_press: 1
            )
        default:
            break
        }

        // When Ctrl/Option/Cmd are held, read `charactersIgnoringModifiers` so
        // `Ctrl+Shift+L`, `Ctrl+Alt+V`, and `Option+1..=9` never get distorted into dead chars.
        let useUnmodified = !event.modifierFlags.intersection([.control, .option, .command]).isEmpty
        let text = useUnmodified
            ? (event.charactersIgnoringModifiers ?? event.characters ?? "")
            : (event.characters ?? event.charactersIgnoringModifiers ?? "")
        guard let firstScalar = text.unicodeScalars.first, firstScalar.isASCII else {
            return nil
        }

        let byteVal = UInt8(firstScalar.value)
        guard byteVal >= 0x21 && byteVal <= 0x7E else {
            return nil
        }

        let finalMods = isKeypadKeyCode(event.keyCode)
            ? (mods | UInt32(BANGLA_MOD_KEYPAD.rawValue))
            : mods

        return BanglaKeyEvent(
            keyval: UInt32(BANGLA_KEY_CHAR.rawValue),
            ascii: byteVal,
            modifiers: finalMods,
            is_press: 1
        )
    }
}
