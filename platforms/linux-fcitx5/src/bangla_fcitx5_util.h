/* SPDX-License-Identifier: LGPL-2.1-or-later */
#pragma once

#include <cstddef>
#include <string>

namespace bangla_fcitx5 {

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
