/* SPDX-License-Identifier: LGPL-2.1-or-later */
#pragma once

#include <algorithm>
#include <cctype>
#include <cstddef>
#include <string>
#include <string_view>

namespace bangla_fcitx5 {

enum class PreeditMode {
    Auto,
    Inline,
    Plain,
    Panel,
};

inline std::string toLowerAscii(std::string_view raw) {
    std::string out;
    out.reserve(raw.size());
    for (const char ch : raw) {
        out.push_back(static_cast<char>(std::tolower(static_cast<unsigned char>(ch))));
    }
    return out;
}

inline std::string_view trimAscii(std::string_view s) noexcept {
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.front())) != 0) {
        s.remove_prefix(1);
    }
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.back())) != 0) {
        s.remove_suffix(1);
    }
    return s;
}

inline PreeditMode parsePreeditMode(std::string_view raw) {
    const std::string lower = toLowerAscii(trimAscii(raw));
    if (lower == "inline" || lower == "underline") {
        return PreeditMode::Inline;
    }
    if (lower == "plain" || lower == "no_underline" || lower == "nounderline") {
        return PreeditMode::Plain;
    }
    if (lower == "panel" || lower == "external" || lower == "popup") {
        return PreeditMode::Panel;
    }
    return PreeditMode::Auto;
}

inline bool isQtOrDtkProgram(std::string_view program) {
    if (program.empty()) {
        return false;
    }
    const std::string lower = toLowerAscii(program);
    static constexpr std::string_view kNeedles[] = {
        "deepin-editor",
        "dde-",
        "dtk",
        "kate",
        "kwrite",
        "konsole",
        "qterminal",
        "featherpad",
        "qtcreator",
        "kdevelop",
        "texstudio",
        "keepassxc",
        "qownnotes",
        "falkon",
        "okular",
    };
    return std::any_of(std::begin(kNeedles), std::end(kNeedles), [&](std::string_view needle) {
        return lower.find(needle) != std::string::npos;
    });
}

inline PreeditMode resolveEffectivePreeditMode(
    PreeditMode configured,
    bool envForceExternal,
    std::string_view program) {
    if (envForceExternal) {
        return PreeditMode::Panel;
    }
    if (configured == PreeditMode::Auto) {
        // Qt/DTK editors often split HarfBuzz Indic conjunct shaping across underlined
        // QInputMethodEvent segments; plain inline preedit preserves cursor placement
        // while keeping conjunct clusters unbroken.
        return isQtOrDtkProgram(program) ? PreeditMode::Plain : PreeditMode::Inline;
    }
    return configured;
}

inline size_t countUtf8Chars(const std::string& s) noexcept {
    size_t count = 0;
    for (const unsigned char b : s) {
        if ((b & 0xC0u) != 0x80u) {
            ++count;
        }
    }
    return count;
}

inline int utf8ByteOffsetForChars(const std::string& s, size_t char_pos) noexcept {
    size_t seen = 0;
    for (size_t i = 0; i < s.size(); ++i) {
        const unsigned char b = static_cast<unsigned char>(s[i]);
        if ((b & 0xC0u) != 0x80u) {
            if (seen == char_pos) {
                return static_cast<int>(i);
            }
            ++seen;
        }
    }
    return static_cast<int>(s.size());
}

} // namespace bangla_fcitx5
