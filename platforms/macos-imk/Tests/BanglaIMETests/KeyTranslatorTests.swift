import XCTest
import AppKit
@testable import BanglaIME
import BanglaCBridge

final class KeyTranslatorTests: XCTestCase {
    func testFnVoiceHotkeyExcludesShiftAndMatchesPlainF7() {
        guard let plainF7 = NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: [],
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: "",
            charactersIgnoringModifiers: "",
            isARepeat: false,
            keyCode: 0x62
        ) else {
            return XCTFail("Failed constructing plain F7 event")
        }
        XCTAssertTrue(KeyTranslator.isVoiceToggleHotkey(event: plainF7))

        guard let shiftF7 = NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: [.shift],
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: "",
            charactersIgnoringModifiers: "",
            isARepeat: false,
            keyCode: 0x62
        ) else {
            return XCTFail("Failed constructing Shift+F7 event")
        }
        XCTAssertFalse(KeyTranslator.isVoiceToggleHotkey(event: shiftF7))
    }

    func testModifierCombosUseCharactersIgnoringModifiersForCtrlShiftAndOption() {
        // Control+Shift+L produces control code "\u{0C}" in `characters` on macOS,
        // so KeyTranslator must consult `charactersIgnoringModifiers` ("L").
        guard let ctrlShiftL = NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: [.control, .shift],
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: "\u{0C}",
            charactersIgnoringModifiers: "L",
            isARepeat: false,
            keyCode: 0x25
        ) else {
            return XCTFail("Failed constructing Ctrl+Shift+L event")
        }
        let translated = KeyTranslator.translate(event: ctrlShiftL)
        XCTAssertNotNil(translated)
        XCTAssertEqual(translated?.ascii, UInt8(ascii: "L"))
        XCTAssertEqual((translated?.modifiers ?? 0) & UInt32(BANGLA_MOD_CTRL.rawValue), UInt32(BANGLA_MOD_CTRL.rawValue))
        XCTAssertEqual((translated?.modifiers ?? 0) & UInt32(BANGLA_MOD_SHIFT.rawValue), UInt32(BANGLA_MOD_SHIFT.rawValue))

        // Option+1 produces "¡" on US macOS keyboards; KeyTranslator must decode '1' for Alt+1 selection.
        guard let opt1 = NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: [.option],
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: "¡",
            charactersIgnoringModifiers: "1",
            isARepeat: false,
            keyCode: 0x12
        ) else {
            return XCTFail("Failed constructing Option+1 event")
        }
        let optTranslated = KeyTranslator.translate(event: opt1)
        XCTAssertNotNil(optTranslated)
        XCTAssertEqual(optTranslated?.ascii, UInt8(ascii: "1"))
        XCTAssertEqual((optTranslated?.modifiers ?? 0) & UInt32(BANGLA_MOD_ALT.rawValue), UInt32(BANGLA_MOD_ALT.rawValue))

        // Control+Shift+E resolves cleanly via charactersIgnoringModifiers for Emoji Picker hotkey.
        guard let ctrlShiftE = NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: [.control, .shift],
            timestamp: 0,
            windowNumber: 0,
            context: nil,
            characters: "\u{05}",
            charactersIgnoringModifiers: "E",
            isARepeat: false,
            keyCode: 0x0E
        ) else {
            return XCTFail("Failed constructing Ctrl+Shift+E event")
        }
        let emojiTranslated = KeyTranslator.translate(event: ctrlShiftE)
        XCTAssertNotNil(emojiTranslated)
        XCTAssertEqual(emojiTranslated?.ascii, UInt8(ascii: "E"))
        XCTAssertEqual((emojiTranslated?.modifiers ?? 0) & UInt32(BANGLA_MOD_CTRL.rawValue), UInt32(BANGLA_MOD_CTRL.rawValue))
        XCTAssertEqual((emojiTranslated?.modifiers ?? 0) & UInt32(BANGLA_MOD_SHIFT.rawValue), UInt32(BANGLA_MOD_SHIFT.rawValue))
    }
}
