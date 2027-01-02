/* SPDX-License-Identifier: LGPL-2.1-or-later */
#include "../src/bangla_fcitx5_util.h"

extern "C" {
#include "bangla_core.h"
}

#include <cassert>
#include <cstring>
#include <iostream>
#include <string>

int main() {
    using bangla_fcitx5::countUtf8Chars;
    using bangla_fcitx5::utf8ByteOffsetForChars;

    // 1. UTF-8 Unicode scalar counting for Bengali conjuncts & Voice undo_last.
    const std::string bengali = "\xe0\xa6\x86\xe0\xa6\xae\xe0\xa6\xbf"; // "আমি" (9 bytes, 3 scalars)
    assert(bengali.size() == 9);
    assert(countUtf8Chars(bengali) == 3);
    assert(utf8ByteOffsetForChars(bengali, 0) == 0);
    assert(utf8ByteOffsetForChars(bengali, 1) == 3);
    assert(utf8ByteOffsetForChars(bengali, 2) == 6);
    assert(utf8ByteOffsetForChars(bengali, 3) == 9);
    assert(utf8ByteOffsetForChars(bengali, 99) == 9);

    const std::string mixed = "a\xf0\x9f\x98\x80\xe0\xa6\x95"; // 1-byte + 4-byte emoji + 3-byte 'ক'
    assert(countUtf8Chars(mixed) == 3);
    assert(utf8ByteOffsetForChars(mixed, 1) == 1);
    assert(utf8ByteOffsetForChars(mixed, 2) == 5);

    // 1b. Preedit shaping mode resolution for Qt/DTK vs GTK/Chromium/env override.
    using bangla_fcitx5::PreeditMode;
    using bangla_fcitx5::isQtOrDtkProgram;
    using bangla_fcitx5::parsePreeditMode;
    using bangla_fcitx5::resolveEffectivePreeditMode;
    assert(parsePreeditMode("auto") == PreeditMode::Auto);
    assert(parsePreeditMode("PLAIN") == PreeditMode::Plain);
    assert(parsePreeditMode(" panel ") == PreeditMode::Panel);
    assert(parsePreeditMode("inline") == PreeditMode::Inline);
    assert(parsePreeditMode("unknown") == PreeditMode::Auto);
    assert(isQtOrDtkProgram("deepin-editor"));
    assert(isQtOrDtkProgram("org.kde.kate"));
    assert(!isQtOrDtkProgram("firefox"));
    assert(resolveEffectivePreeditMode(PreeditMode::Auto, false, "deepin-editor") == PreeditMode::Plain);
    assert(resolveEffectivePreeditMode(PreeditMode::Auto, false, "firefox") == PreeditMode::Inline);
    assert(resolveEffectivePreeditMode(PreeditMode::Auto, true, "firefox") == PreeditMode::Panel);
    assert(resolveEffectivePreeditMode(PreeditMode::Inline, false, "deepin-editor") == PreeditMode::Inline);

    // 2. Live FFI integration parity for Fcitx5 host hotkeys & preedit flush on mode switch.
    BanglaEngine* engine = bangla_engine_new();
    assert(engine != nullptr);
    const char* defaultIni = "layout=phonetic\nemoji_picker_hotkey=Ctrl+Alt+E\n";
    assert(bangla_engine_apply_config_ini_utf8(
        engine, reinterpret_cast<const uint8_t*>(defaultIni), std::strlen(defaultIni)) == BANGLA_OK);

    BanglaKeyEvent f7{};
    f7.keyval = BANGLA_KEY_FUNCTION;
    f7.ascii = 7;
    f7.is_press = 1;
    assert(bangla_engine_match_host_command(engine, f7) == BANGLA_CMD_TOGGLE_VOICE);

    BanglaKeyEvent shiftF7 = f7;
    shiftF7.modifiers = BANGLA_MOD_SHIFT;
    assert(bangla_engine_match_host_command(engine, shiftF7) == BANGLA_CMD_NONE);

    BanglaKeyEvent f8{};
    f8.keyval = BANGLA_KEY_FUNCTION;
    f8.ascii = 8;
    f8.is_press = 1;
    assert(bangla_engine_match_host_command(engine, f8) == BANGLA_CMD_TOGGLE_TOPBAR);

    BanglaKeyEvent f9{};
    f9.keyval = BANGLA_KEY_FUNCTION;
    f9.ascii = 9;
    f9.is_press = 1;
    assert(bangla_engine_match_host_command(engine, f9) == BANGLA_CMD_OPEN_LAYOUT_VIEWER);

    BanglaKeyEvent f12{};
    f12.keyval = BANGLA_KEY_FUNCTION;
    f12.ascii = 12;
    f12.is_press = 1;
    assert(bangla_engine_match_host_command(engine, f12) == BANGLA_CMD_NONE);

    BanglaKeyEvent ctrlAltE{};
    ctrlAltE.keyval = BANGLA_KEY_CHAR;
    ctrlAltE.ascii = 'e';
    ctrlAltE.modifiers = BANGLA_MOD_CTRL | BANGLA_MOD_ALT;
    ctrlAltE.is_press = 1;
    assert(bangla_engine_match_host_command(engine, ctrlAltE) == BANGLA_CMD_OPEN_EMOJI_PICKER);

    // Type 'a' then turn off Bangla mode -> preedit flushes cleanly via output.
    BanglaKeyEvent typeA{};
    typeA.keyval = BANGLA_KEY_CHAR;
    typeA.ascii = 'a';
    typeA.is_press = 1;
    BanglaOutput out = bangla_engine_process_key(engine, typeA);
    assert(out.status == BANGLA_OK && out.consume == 1);
    assert(out.cursor_chars == 1);
    const std::string pre(reinterpret_cast<const char*>(out.preedit_utf8), out.preedit_len);
    assert(utf8ByteOffsetForChars(pre, out.cursor_chars) == static_cast<int>(pre.size()));

    BanglaOutput off = bangla_engine_set_bangla_mode_with_output(engine, 0);
    assert(off.status == BANGLA_OK && off.consume == 1 && off.commit_len > 0);
    assert(bangla_engine_get_bangla_mode(engine) == 0);

    // 3. Conjunct + trailing matra + Space commit parity (`rabbi` + Space -> exact NFC "রাব্বি ").
    assert(bangla_engine_set_bangla_mode_with_output(engine, 1).status == BANGLA_OK);
    const std::string rabbiExpected =
        "\xe0\xa6\xb0\xe0\xa6\xbe\xe0\xa6\xac\xe0\xa7\x8d\xe0\xa6\xac\xe0\xa6\xbf";
    for (const char ch : std::string("rabbi")) {
        BanglaKeyEvent ev{};
        ev.keyval = BANGLA_KEY_CHAR;
        ev.ascii = static_cast<uint8_t>(ch);
        ev.is_press = 1;
        out = bangla_engine_process_key(engine, ev);
        assert(out.status == BANGLA_OK && out.consume == 1);
    }
    const std::string rabbiPre(reinterpret_cast<const char*>(out.preedit_utf8), out.preedit_len);
    assert(rabbiPre == rabbiExpected);
    BanglaKeyEvent space{};
    space.keyval = BANGLA_KEY_SPACE;
    space.ascii = ' ';
    space.is_press = 1;
    out = bangla_engine_process_key(engine, space);
    assert(out.status == BANGLA_OK && out.consume == 1);
    const std::string rabbiCommit(reinterpret_cast<const char*>(out.commit_utf8), out.commit_len);
    assert(rabbiCommit == rabbiExpected + " ");

    bangla_engine_free(engine);
    std::cout << "Fcitx5 C++ addon & FFI helper tests passed.\n";
    return 0;
}
