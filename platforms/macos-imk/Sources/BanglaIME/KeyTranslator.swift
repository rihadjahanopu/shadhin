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
    private static let kVKF7: UInt16 = 0x62

    static func isVoiceToggleHotkey(event: NSEvent) -> Bool {
        guard event.type == .keyDown else { return false }
        if event.keyCode == kVKF7 && event.modifierFlags.intersection([.command, .control, .option]).isEmpty {
            return true
        }
        let text = (event.charactersIgnoringModifiers ?? "").lowercased()
        return text == "v"
            && event.modifierFlags.contains(.control)
            && event.modifierFlags.contains(.option)
            && !event.modifierFlags.contains(.command)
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
        default:
            break
        }

        // Ignore Command / Control / Option+letter shortcuts early except Alt+1..=9 candidate picks.
        let text = event.characters ?? event.charactersIgnoringModifiers ?? ""
        guard let firstScalar = text.unicodeScalars.first, firstScalar.isASCII else {
            return nil
        }

        let byteVal = UInt8(firstScalar.value)
        guard byteVal >= 0x21 && byteVal <= 0x7E else {
            return nil
        }

        return BanglaKeyEvent(
            keyval: UInt32(BANGLA_KEY_CHAR.rawValue),
            ascii: byteVal,
            modifiers: mods,
            is_press: 1
        )
    }
}
