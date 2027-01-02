#!/usr/bin/env python3
"""Synchronize and validate Shadhin README.md, README.bn.md, and SVG assets.

Single-source-of-truth documentation generator using pure Python stdlib.

Usage:
  python3 scripts/sync_readme.py --write   # Regenerate SVGs and AUTO marker blocks
  python3 scripts/sync_readme.py --check   # Fail non-zero on drift, broken links, or bad SVGs
"""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import sys
import urllib.parse
import unicodedata
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape as xml_escape


ROOT = Path(__file__).resolve().parents[1]
README_EN = ROOT / "README.md"
README_BN = ROOT / "README.bn.md"
ASSETS_DIR = ROOT / "data" / "assets"
SCREENSHOTS_DIR = ROOT / "data" / "screenshots"
LOGO_SVG = ROOT / "data" / "icons" / "shadhin.svg"
WORDS_TSV = ROOT / "data" / "bn_words.tsv"
LAYOUTS_RS = ROOT / "core" / "bangla-core" / "src" / "layout" / "mod.rs"
CONJUNCTS_RS = ROOT / "core" / "bangla-core" / "src" / "conjuncts.rs"
SHORTCUTS_RS = ROOT / "core" / "bangla-core" / "src" / "phonetic" / "shortcuts.rs"
SUFFIX_RS = ROOT / "core" / "bangla-core" / "src" / "phonetic" / "suffix.rs"
EMOJI_RS = ROOT / "core" / "bangla-core" / "src" / "emoji" / "data.rs"
THEME_RS = ROOT / "platforms" / "bangla-gui-support" / "src" / "theme.rs"
SYLOTI_MOD_RS = ROOT / "core" / "bangla-core" / "src" / "syloti" / "mod.rs"
SYLOTI_CONVERT_RS = ROOT / "core" / "bangla-core" / "src" / "syloti" / "convert.rs"
SYLOTI_CONJUNCTS_RS = ROOT / "core" / "bangla-core" / "src" / "syloti" / "conjuncts.rs"
SYLOTI_WORDS_TSV = ROOT / "data" / "syloti_words.tsv"

MAX_SVG_BYTES = 35 * 1024
FONT_SANS = (
    "'Segoe UI', 'Inter', -apple-system, BlinkMacSystemFont, "
    "'Noto Sans Bengali', 'Nirmala UI', 'Kohinoor Bangla', sans-serif"
)
FONT_BN = (
    "'Noto Sans Bengali', 'Hind Siliguri', 'Nirmala UI', "
    "'Kohinoor Bangla', 'Segoe UI', sans-serif"
)
FONT_SYL = (
    "'Noto Sans Syloti Nagri', 'Segoe UI Historic', 'FreeSans', 'Segoe UI', sans-serif"
)
FONT_MONO = (
    "'Cascadia Code', 'JetBrains Mono', 'Fira Code', "
    "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"
)

SCREENSHOT_SLOTS = (
    (
        "settings-general.png",
        "Settings — General (v0.6.0)",
        "One-click starter presets, bilingual UI, live auto-apply & grouped navigation.",
        "সেটিংস — সাধারণ (v0.6.0)",
        "স্টার্টার প্রিসেট, বাংলা/ইংরেজি UI, লাইভ অটো-অ্যাপ্লাই ও গোছানো সাইডবার।",
    ),
    (
        "settings-themes.png",
        "Appearance & Theme Builder",
        "Live miniature previews plus Nord, Dracula, Catppuccin, Solarized & AMOLED presets.",
        "থিম ও কাস্টম কালার বিল্ডার",
        "লাইভ থিম প্রিভিউ এবং Nord, Dracula, Catppuccin, Solarized ও AMOLED প্রিসেট।",
    ),
    (
        "layout-viewer-ansi60.png",
        "Interactive ANSI 60% Layout Viewer",
        "3D PBT keycaps, live LEDs, Practice mode, finger zones & multi-key cheat chips.",
        "ইন্টার‍্যাক্টিভ ANSI 60% কিবোর্ড ভিউয়ার",
        "3D PBT কি-ক্যাপ, লাইভ LED, প্র্যাকটিস মোড, ফিঙ্গার জোন ও শর্টকাট চিপ।",
    ),
    (
        "typing-bangla-notepad.png",
        "Live Bengali Typing (Windows 11 Notepad)",
        "Smart NFC output with ranked offline FST dictionary suggestions & English hints.",
        "লাইভ বাংলা টাইপিং (Windows 11 Notepad)",
        "নির্ভুল ইউনিকোড আউটপুট ও র‍্যাঙ্কড অফলাইন ডিকশনারি সাজেশন।",
    ),
    (
        "typing-sylheti-notepad.png",
        "Syloti Nagri Script Support (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)",
        "Avro-aligned Sylheti Phonetic typing with dedicated 95k Syloti Nagri suggestions.",
        "সিলেটি নাগরী সাপোর্ট (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)",
        "অভ্র-সমঞ্জস সিলেটি ফোনেটিক টাইপিং ও আলাদা ৯৫ হাজার শব্দের সাজেশন।",
    ),
    (
        "top-bar-floating.png",
        "Floating Translucent Top Bar (382×44)",
        "Always-accessible compact dock with mode, layout, numeral, voice & context pill.",
        "ভাসমান টপ বার (382×44)",
        "মোড, লেআউট, সংখ্যা, ভয়েস ও EN/বা ব্যাজসহ কমপ্যাক্ট ফ্লোটিং ডক।",
    ),
)


def extract_word_count() -> int:
    with WORDS_TSV.open("r", encoding="utf-8") as fh:
        return sum(1 for _ in fh)


def extract_syloti_word_count() -> int:
    with SYLOTI_WORDS_TSV.open("r", encoding="utf-8") as fh:
        return sum(1 for line in fh if line.strip() and not line.lstrip().startswith("#"))


def extract_syloti_consts() -> dict[str, str]:
    src = SYLOTI_CONVERT_RS.read_text(encoding="utf-8")
    consts: dict[str, str] = {}
    for name, hex_cp in re.findall(r"pub const (SYLOTI_\w+):\s*char\s*=\s*'\\u\{([0-9A-Fa-f]+)\}';", src):
        consts[name] = chr(int(hex_cp, 16))
    if not consts:
        raise RuntimeError("Could not parse SYLOTI_* constants from syloti/convert.rs")
    return consts


def extract_syloti_rules(consts: dict[str, str]) -> list[tuple[str, str, tuple[str, ...]]]:
    src = SYLOTI_MOD_RS.read_text(encoding="utf-8")
    m = re.search(r"static SYLOTI_RULES:\s*&\[SylRule\]\s*=\s*&\[(.*?)\n\];", src, re.S)
    if not m:
        raise RuntimeError("Could not locate SYLOTI_RULES in syloti/mod.rs")
    rules: list[tuple[str, str, tuple[str, ...]]] = []
    for rm in re.finditer(
        r'pattern:\s*"((?:\\.|[^"\\])*)",\s*action:\s*SylAction::(\w+)(?:\(([^)]*)\)|\s*\{([^}]*)\})?',
        m.group(1),
        re.S,
    ):
        pattern = _unescape_rust_str(rm.group(1))
        kind = rm.group(2)
        tup_arg = rm.group(3)
        struct_arg = rm.group(4)
        if kind == "Vowel" and struct_arg:
            im = re.search(r"independent:\s*(SYLOTI_\w+)", struct_arg)
            mm = re.search(r"matra:\s*(SYLOTI_\w+)", struct_arg)
            if not im or not mm:
                raise RuntimeError(f"Malformed Vowel action for pattern {pattern!r}")
            rules.append((pattern, kind, (consts[im.group(1)], consts[mm.group(1)])))
        elif kind == "Consonant" and tup_arg:
            rules.append((pattern, kind, (consts[tup_arg.strip()],)))
        elif kind in ("Cluster", "Sign", "Punct") and tup_arg:
            sm = re.search(r'"((?:\\.|[^"\\])*)"', tup_arg)
            if not sm:
                raise RuntimeError(f"Malformed {kind} action for pattern {pattern!r}")
            rules.append((pattern, kind, (_unescape_rust_str(sm.group(1)),)))
        else:
            rules.append((pattern, kind, ()))
    if not rules:
        raise RuntimeError("Parsed zero rules from SYLOTI_RULES")
    return rules


def extract_syloti_fraction_hints() -> list[tuple[str, str]]:
    src = SYLOTI_MOD_RS.read_text(encoding="utf-8")
    m = re.search(r"const INDIC_FRACTION_HINTS:\s*&\[[^\]]+\]\s*=\s*&\[(.*?)\];", src, re.S)
    if not m:
        raise RuntimeError("Could not locate INDIC_FRACTION_HINTS in syloti/mod.rs")
    return re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', m.group(1))


def extract_syloti_conjuncts() -> list[tuple[str, str, str, str, str, str]]:
    src = SYLOTI_CONJUNCTS_RS.read_text(encoding="utf-8")
    entries = re.findall(
        r'glyph:\s*"([^"]+)",\s*roman:\s*"([^"]+)",\s*'
        r'components:\s*"([^"]+)",\s*category:\s*"([^"]+)",\s*'
        r'example_syl:\s*"([^"]+)",\s*meaning:\s*"([^"]+)"',
        src,
        re.S,
    )
    if not entries:
        raise RuntimeError("Could not parse SYLOTI_CONJUNCT_CATALOG in syloti/conjuncts.rs")
    return entries


def extract_syloti_keycap_map() -> dict[str, str]:
    src = LAYOUTS_RS.read_text(encoding="utf-8")
    sig = "fn sylheti_phonetic_keycap_glyphs(ch: char)"
    start = src.find(sig)
    if start < 0:
        raise RuntimeError(f"Could not locate {sig} in layout/mod.rs")
    body_start = src.find("{", start)
    depth = 0
    end = body_start
    for idx in range(body_start, len(src)):
        c = src[idx]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                end = idx
                break
    body = src[body_start : end + 1]
    mapping: dict[str, str] = {}
    for m in re.finditer(r'((?:\'(?:\\.|[^\'\\])\'\s*\|\s*)*\'(?:\\.|[^\'\\])\')\s*=>\s*"((?:\\.|[^"\\])*)"', body):
        raw_keys, raw_val = m.group(1), m.group(2)
        val = unicodedata.normalize("NFC", _unescape_rust_str(raw_val))
        for km in re.finditer(r"'(\\.|[^'\\])'", raw_keys):
            rk = km.group(1)
            key = rk[1:] if rk.startswith("\\") else rk
            mapping[key] = val
    if not mapping:
        raise RuntimeError("Parsed zero mappings from sylheti_phonetic_keycap_glyphs")
    return mapping


def _is_syloti_consonant(ch: str) -> bool:
    cp = ord(ch)
    return (0xA807 <= cp <= 0xA80A) or (0xA80C <= cp <= 0xA822)


def simulate_syloti(
    text: str,
    rules: list[tuple[str, str, tuple[str, ...]]],
    consts: dict[str, str],
    auto_vowel_forming: bool = True,
    pipe_to_dot: bool = True,
) -> str:
    """Exact Python mirror of SylotiTransliterator::transliterate_with_options."""
    ascii_vowels = set("aeiouAEIOU")
    matra_chars = {
        consts["SYLOTI_SIGN_I"],
        consts["SYLOTI_SIGN_A"],
        consts["SYLOTI_SIGN_U"],
        consts["SYLOTI_SIGN_E"],
        consts["SYLOTI_SIGN_OO"],
    }
    hasanta = consts["SYLOTI_HASANTA"]
    alt_hasanta = consts["SYLOTI_ALT_HASANTA"]
    syl_o = consts["SYLOTI_O"]
    syl_i = consts["SYLOTI_I"]
    syl_u = consts["SYLOTI_U"]
    syl_e = consts["SYLOTI_E"]
    syl_bo = consts["SYLOTI_BO"]
    syl_jo = consts["SYLOTI_JO"]
    syl_ro = consts["SYLOTI_RO"]
    syl_anusvara = consts["SYLOTI_ANUSVARA"]
    syl_dvisvara = consts["SYLOTI_DVISVARA"]
    syl_sign_oo = consts["SYLOTI_SIGN_OO"]

    out: list[str] = []
    pos = 0
    prev = "WordStart"
    n = len(text)
    while pos < n:
        rest = text[pos:]
        if pipe_to_dot and rest.startswith("|") and not rest.startswith("||"):
            out.append(".")
            prev = "WordStart"
            pos += 1
            continue
        matched: tuple[str, str, tuple[str, ...]] | None = None
        for rule in rules:
            pat, kind, args = rule
            if rest.startswith(pat):
                if kind == "Reph" and len(rest) > 2 and rest[2] in ascii_vowels:
                    continue
                matched = rule
                break
        if matched is None:
            ch = rest[0]
            out.append(ch)
            prev = "WordStart" if (ch.isspace() or ch in "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~") else "Other"
            pos += 1
            continue
        pat, kind, args = matched
        if kind == "Vowel":
            out.append(args[1] if prev == "AfterConsonant" else args[0])
            prev = "AfterVowel"
        elif kind == "DiphthongOI":
            if prev == "AfterConsonant":
                out.append(syl_dvisvara)
            else:
                out.extend((syl_o, syl_i))
            prev = "AfterVowel"
        elif kind == "DiphthongOU":
            if prev == "AfterConsonant":
                out.extend((syl_sign_oo, syl_u))
            else:
                out.extend((syl_o, syl_u))
            prev = "AfterVowel"
        elif kind == "InherentO":
            if prev == "AfterConsonant" and auto_vowel_forming:
                prev = "AfterInherentO"
            else:
                out.append(syl_o)
                prev = "AfterVowel"
        elif kind == "Consonant":
            if prev == "AfterConsonant":
                out.append(hasanta)
            out.append(args[0])
            prev = "AfterConsonant"
        elif kind == "Cluster":
            seq = args[0]
            if prev == "AfterConsonant" and seq and _is_syloti_consonant(seq[0]):
                out.append(hasanta)
            out.append(seq)
            last = seq[-1] if seq else ""
            if last and _is_syloti_consonant(last):
                prev = "AfterConsonant"
            elif last in matra_chars:
                prev = "AfterVowel"
            else:
                prev = "Other"
        elif kind == "Sign":
            out.append(args[0])
            prev = "Other"
        elif kind == "ContextualNg":
            out.append(syl_anusvara)
            prev = "Other"
        elif kind == "ContextualW":
            if prev == "AfterConsonant":
                out.extend((hasanta, syl_bo))
                prev = "AfterConsonant"
            elif prev == "WordStart":
                out.append(syl_o)
                prev = "AfterVowel"
            else:
                out.append(syl_bo)
                prev = "AfterConsonant"
        elif kind == "ContextualY":
            if prev == "WordStart":
                out.append(syl_jo)
                prev = "AfterConsonant"
            elif prev == "AfterConsonant":
                out.extend((hasanta, syl_jo))
                prev = "AfterConsonant"
            else:
                out.append(syl_e)
                prev = "AfterVowel"
        elif kind == "ForcedJophola":
            if prev == "AfterConsonant":
                out.append(hasanta)
            out.append(syl_jo)
            prev = "AfterConsonant"
        elif kind == "Reph":
            if prev == "AfterConsonant":
                out.append(hasanta)
            out.extend((syl_ro, hasanta))
            prev = "AfterExplicitHasanta"
        elif kind == "Hasanta":
            joined = "".join(out)
            if joined and not joined.endswith(hasanta):
                out.append(hasanta)
            prev = "AfterExplicitHasanta"
        elif kind == "AltHasanta":
            if prev == "AfterConsonant":
                out.append(alt_hasanta)
            prev = "Other"
        elif kind == "Punct":
            out.append(args[0])
            prev = "WordStart"
        else:
            raise RuntimeError(f"Unhandled SylAction kind: {kind}")
        pos += len(pat)
    return unicodedata.normalize("NFC", "".join(out))


def extract_layout_count() -> int:
    src = LAYOUTS_RS.read_text(encoding="utf-8")
    m = re.search(r"pub const ALL:\s*&'static\s*\[Self\]\s*=\s*&\[(.*?)\];", src, re.S)
    if not m:
        raise RuntimeError("Could not locate LayoutKind::ALL in layout/mod.rs")
    return len(re.findall(r"Self::\w+", m.group(1)))


def extract_shortcuts() -> list[tuple[str, list[str]]]:
    src = SHORTCUTS_RS.read_text(encoding="utf-8")
    rows = re.findall(r'\("([^"]+)",\s*&\[([^\]]+)\]\)', src)
    return [(k, re.findall(r'"([^"]+)"', raw)) for k, raw in rows]


def extract_conjuncts() -> list[tuple[str, str, str, str]]:
    src = CONJUNCTS_RS.read_text(encoding="utf-8")
    return re.findall(
        r'glyph:\s*"([^"]+)",\s*breakdown:\s*"([^"]+)",\s*'
        r'phonetic:\s*"([^"]+)",\s*example_bn:\s*"([^"]+)"',
        src,
        re.S,
    )


def extract_suffix_count() -> int:
    src = SUFFIX_RS.read_text(encoding="utf-8")
    m = re.search(r"static PRODUCTIVE_SUFFIXES:[^=]+=\s*&\[(.*?)\];", src, re.S)
    if not m:
        raise RuntimeError("Could not locate PRODUCTIVE_SUFFIXES in phonetic/suffix.rs")
    return len(re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', m.group(1)))


def extract_emoji_count() -> int:
    src = EMOJI_RS.read_text(encoding="utf-8")
    return len(re.findall(r'^\s*e!\("', src, re.M))


def _hex6(rgba_token: str) -> str:
    return f"#{rgba_token[:6].lower()}"


def extract_themes() -> list[tuple[str, str, str, str, str, str, str, str, str]]:
    """Parse exact hex tokens from platforms/bangla-gui-support/src/theme.rs."""
    src = THEME_RS.read_text(encoding="utf-8")
    display_meta = {
        "GraphiteDark": ("Graphite Dark", "Default"),
        "AvroClassicBlue": ("Avro Classic Blue", "Classic"),
        "EmeraldBangla": ("Emerald Bangla", "Heritage"),
        "DaylightPaper": ("Daylight Paper", "Light"),
    }
    order = ("GraphiteDark", "AvroClassicBlue", "EmeraldBangla", "DaylightPaper")
    parsed: dict[str, tuple[str, str, str, str, str, str, str, str, str]] = {}

    for kind in order:
        m = re.search(rf"ThemeKind::{kind}\s*=>\s*Self\s*\{{(.*?)\}},", src, re.S)
        if not m:
            raise RuntimeError(f"Could not parse ThemeKind::{kind} from theme.rs")
        body = m.group(1)

        def pick(field: str) -> str:
            fm = re.search(rf"{field}:\s*rgba\(0x([0-9a-fA-F]{{8}})\)", body)
            if not fm:
                raise RuntimeError(f"Missing {field} in ThemeKind::{kind}")
            return _hex6(fm.group(1))

        title, subtitle = display_meta[kind]
        parsed[kind] = (
            title,
            subtitle,
            pick("bg_window"),
            pick("bg_surface"),
            pick("accent"),
            pick("accent_secondary"),
            pick("text_primary"),
            pick("text_secondary"),
            pick("border"),
        )

    custom_m = re.search(
        r'ThemeKind::Custom\s*=>\s*Self::from_custom_hex\("#([0-9a-fA-F]{6})",\s*"#([0-9a-fA-F]{6})"\)',
        src,
    )
    if not custom_m:
        raise RuntimeError("Could not parse ThemeKind::Custom defaults from theme.rs")
    c_acc = f"#{custom_m.group(1).lower()}"
    c_bg = f"#{custom_m.group(2).lower()}"
    themes = [parsed[k] for k in order]
    themes.append(
        ("Custom Theme", "Hex Builder", c_bg, "#2c303a", c_acc, "#6366f1", "#f3f4f6", "#9ca3af", "#3e4452")
    )
    return themes


def load_logo_inner_paths() -> str:
    raw = LOGO_SVG.read_text(encoding="utf-8")
    fills = {
        "cls-1": "#f1f5f8",
        "cls-2": "#a5c0c9",
        "cls-3": "#8a9da4",
        "cls-4": "#2a4150",
    }
    paths = re.findall(r"<path\b[^>]*/>", raw)
    if not paths:
        raise RuntimeError("Could not extract paths from data/icons/shadhin.svg")
    inlined = []
    for p in paths:
        m = re.search(r'class="(cls-\d+)"', p)
        if m:
            p = p.replace(f'class="{m.group(1)}"', f'fill="{fills[m.group(1)]}"')
        inlined.append(p)
    return "\n      ".join(inlined)


def make_hero(mode: str, logo_paths: str, word_count: int, conjunct_count: int) -> str:
    dark = mode == "dark"
    pfx = "hd" if dark else "hl"
    bg_a = "#0b0f14" if dark else "#f4f7fb"
    bg_b = "#111824" if dark else "#e7effa"
    glow_1 = "#10b981" if dark else "#2563eb"
    glow_2 = "#6366f1" if dark else "#0d9488"
    glow_op = "0.20" if dark else "0.14"
    stroke_frame = "#263041" if dark else "#cbd5e1"
    fg_main = "#f3f4f6" if dark else "#0f172a"
    fg_muted = "#9ca3af" if dark else "#475569"
    accent = "#10b981" if dark else "#2563eb"
    accent_op = "0.14" if dark else "0.10"
    accent_border_op = "0.42" if dark else "0.35"
    accent_text = "#6ee7b7" if dark else "#1d4ed8"
    on_accent = "#042f2e" if dark else "#ffffff"
    pill_bg = "#161b24" if dark else "#ffffff"
    pill_border = "#2c3648" if dark else "#cbd5e1"
    card_bg = "#151a23" if dark else "#ffffff"
    icon_fg = "#cbd5e1" if dark else "#334155"
    grid_color = "#1f2937" if dark else "#cbd5e1"
    grid_op = "0.28" if dark else "0.35"

    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 360" width="1200" height="360" role="img" aria-label="Shadhin — Offline-first Bengali typing and pure-Rust voice dictation">
  <defs>
    <linearGradient id="{pfx}-bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{bg_a}"/>
      <stop offset="100%" stop-color="{bg_b}"/>
    </linearGradient>
    <radialGradient id="{pfx}-g1" cx="0.16" cy="0.20" r="0.52">
      <stop offset="0%" stop-color="{glow_1}" stop-opacity="{glow_op}"/>
      <stop offset="100%" stop-color="{glow_1}" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="{pfx}-g2" cx="0.86" cy="0.72" r="0.48">
      <stop offset="0%" stop-color="{glow_2}" stop-opacity="{glow_op}"/>
      <stop offset="100%" stop-color="{glow_2}" stop-opacity="0"/>
    </radialGradient>
    <pattern id="{pfx}-dots" width="28" height="28" patternUnits="userSpaceOnUse">
      <circle cx="2" cy="2" r="1" fill="{grid_color}" opacity="{grid_op}"/>
    </pattern>
    <clipPath id="{pfx}-clip">
      <rect x="2" y="2" width="1196" height="356" rx="24"/>
    </clipPath>
    <linearGradient id="{pfx}-topbar-glow" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="{glow_1}" stop-opacity="0.22"/>
      <stop offset="50%" stop-color="{card_bg}" stop-opacity="0.96"/>
      <stop offset="100%" stop-color="{glow_2}" stop-opacity="0.18"/>
    </linearGradient>
  </defs>

  <g clip-path="url(#{pfx}-clip)">
    <rect x="0" y="0" width="1200" height="360" fill="url(#{pfx}-bg)"/>
    <rect x="0" y="0" width="1200" height="360" fill="url(#{pfx}-dots)"/>
    <rect x="0" y="0" width="1200" height="360" fill="url(#{pfx}-g1)"/>
    <rect x="0" y="0" width="1200" height="360" fill="url(#{pfx}-g2)"/>

    <!-- Left Identity Column -->
    <g transform="translate(64, 52)">
      <rect x="0" y="0" width="88" height="88" rx="22" fill="{card_bg}" stroke="{stroke_frame}" stroke-width="1.5"/>
      <g transform="translate(6, 6) scale(0.07037)">
      {logo_paths}
      </g>

      <text x="110" y="48" font-family="{FONT_SANS}" font-size="46" font-weight="800" fill="{fg_main}" letter-spacing="-0.8">Shadhin<tspan font-family="{FONT_BN}" font-size="34" font-weight="700" fill="{accent}" letter-spacing="0" dx="14">· স্বাধীন</tspan></text>
      <text x="112" y="76" font-family="{FONT_SANS}" font-size="15.5" font-weight="500" fill="{fg_muted}">Bengali Input Method Engine &amp; Offline Voice Dictation</text>
    </g>

    <text x="64" y="192" font-family="{FONT_SANS}" font-size="18.5" font-weight="600" fill="{fg_main}">One safe-Rust language core. Native on Linux, Windows &amp; macOS.</text>
    <text x="64" y="222" font-family="{FONT_SANS}" font-size="14.5" fill="{fg_muted}">Avro Phonetic · 7 Unicode NFC layouts · Zero global hooks</text>
    <text x="64" y="244" font-family="{FONT_SANS}" font-size="14.5" fill="{fg_muted}">100% local typing &amp; pure-Rust offline voice dictation</text>

    <!-- Feature Pills -->
    <g transform="translate(64, 272)" font-family="{FONT_SANS}" font-size="13" font-weight="600">
      <rect x="0" y="0" width="112" height="34" rx="17" fill="{accent}" fill-opacity="{accent_op}" stroke="{accent}" stroke-opacity="{accent_border_op}" stroke-width="1.2"/>
      <circle cx="18" cy="17" r="4" fill="{accent}"/>
      <text x="30" y="21.5" fill="{accent_text}">Rust 1.95+</text>

      <rect x="124" y="0" width="134" height="34" rx="17" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="191" y="21.5" text-anchor="middle" fill="{fg_main}">{word_count:,} FST Words</text>

      <rect x="270" y="0" width="128" height="34" rx="17" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="334" y="21.5" text-anchor="middle" fill="{fg_main}">{conjunct_count} Conjuncts</text>

      <rect x="410" y="0" width="150" height="34" rx="17" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="485" y="21.5" text-anchor="middle" fill="{fg_main}">MIT / Apache-2.0</text>
    </g>

    <!-- Right Stylized UI Preview -->
    <g transform="translate(706, 62)">
      <!-- Compact Top Bar Pill (348x44 inspired) -->
      <rect x="0" y="0" width="424" height="54" rx="27" fill="url(#{pfx}-topbar-glow)" stroke="{stroke_frame}" stroke-width="1.5"/>
      <!-- Grip dots -->
      <g fill="{fg_muted}" opacity="0.7" transform="translate(22, 18)">
        <circle cx="2" cy="2" r="1.6"/><circle cx="8" cy="2" r="1.6"/>
        <circle cx="2" cy="9" r="1.6"/><circle cx="8" cy="9" r="1.6"/>
        <circle cx="2" cy="16" r="1.6"/><circle cx="8" cy="16" r="1.6"/>
      </g>
      <!-- Mini logo tile -->
      <rect x="42" y="12" width="30" height="30" rx="8" fill="{card_bg}" stroke="{pill_border}" stroke-width="1"/>
      <text x="57" y="32" text-anchor="middle" font-family="{FONT_BN}" font-size="14" font-weight="700" fill="{fg_main}">স্বা</text>
      <line x1="84" y1="15" x2="84" y2="39" stroke="{pill_border}" stroke-width="1.2"/>
      <!-- Mode dot -->
      <circle cx="109" cy="27" r="11" fill="{accent}" fill-opacity="{accent_op}" stroke="{accent}" stroke-opacity="{accent_border_op}" stroke-width="1"/>
      <text x="109" y="31.5" text-anchor="middle" font-family="{FONT_BN}" font-size="12" font-weight="700" fill="{accent_text}">বা</text>
      <!-- Sparkles phonetic icon -->
      <path d="M148 18l2.2 5.4 5.4 2.2-5.4 2.2-2.2 5.4-2.2-5.4-5.4-2.2 5.4-2.2Z" fill="{accent}"/>
      <!-- Numeral 12 / ১২ capsule -->
      <rect x="174" y="12" width="52" height="30" rx="15" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="200" y="31.5" text-anchor="middle" font-family="{FONT_BN}" font-size="13" font-weight="700" fill="{fg_main}">১২৩</text>
      <!-- Mic -->
      <g stroke="{icon_fg}" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round" transform="translate(242, 16)">
        <rect x="7" y="2" width="6" height="10" rx="3"/>
        <path d="M4 9a6 6 0 0 0 12 0"/><path d="M10 15v4"/>
      </g>
      <!-- Keyboard -->
      <g stroke="{icon_fg}" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round" transform="translate(280, 16)">
        <rect x="1" y="4" width="18" height="13" rx="2.5"/>
        <path d="M5 13h10"/><path d="M5 8.5h1M10 8.5h1M15 8.5h1"/>
      </g>
      <!-- Smile -->
      <g stroke="{icon_fg}" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round" transform="translate(318, 16)">
        <circle cx="10" cy="10.5" r="8"/><path d="M6.8 12.5s1.4 1.8 3.2 1.8 3.2-1.8 3.2-1.8"/>
      </g>
      <!-- Sliders -->
      <g stroke="{icon_fg}" stroke-width="1.8" fill="none" stroke-linecap="round" transform="translate(356, 16)">
        <path d="M2 6h16"/><circle cx="12" cy="6" r="2" fill="{card_bg}"/>
        <path d="M2 14h16"/><circle cx="7" cy="14" r="2" fill="{card_bg}"/>
      </g>
      <!-- Tray dot -->
      <circle cx="398" cy="27" r="4" fill="{accent}"/>

      <!-- Non-forcing Candidate Popup -->
      <rect x="0" y="76" width="424" height="104" rx="18" fill="{card_bg}" stroke="{accent}" stroke-opacity="{accent_border_op}" stroke-width="1.5"/>
      <text x="20" y="102" font-family="{FONT_MONO}" font-size="13" fill="{fg_muted}">raw buffer: <tspan fill="{fg_main}" font-weight="600">sonni</tspan></text>
      <text x="404" y="102" text-anchor="end" font-family="{FONT_SANS}" font-size="11" font-weight="600" fill="{accent_text}">#1 literal protected</text>

      <!-- Active #1 Candidate -->
      <rect x="16" y="116" width="122" height="44" rx="11" fill="{accent}"/>
      <text x="77" y="143.5" text-anchor="middle" font-family="{FONT_BN}" font-size="17" font-weight="700" fill="{on_accent}">1. সন্নি</text>

      <!-- Suggestion #2 -->
      <rect x="148" y="116" width="122" height="44" rx="11" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="209" y="143.5" text-anchor="middle" font-family="{FONT_BN}" font-size="17" font-weight="600" fill="{fg_main}">2. সনি</text>

      <!-- Suggestion #3 -->
      <rect x="280" y="116" width="128" height="44" rx="11" fill="{pill_bg}" stroke="{pill_border}" stroke-width="1.2"/>
      <text x="344" y="143.5" text-anchor="middle" font-family="{FONT_BN}" font-size="17" font-weight="600" fill="{fg_main}">3. শনি</text>

      <!-- Click-through F12 Toast -->
      <rect x="92" y="202" width="240" height="36" rx="18" fill="{card_bg}" stroke="{accent}" stroke-opacity="{accent_border_op}" stroke-width="1.3"/>
      <circle cx="114" cy="220" r="5" fill="{accent}"/>
      <text x="220" y="224.5" text-anchor="middle" font-family="{FONT_BN}" font-size="13.5" font-weight="700" fill="{fg_main}">F12 · বাংলা মোড চালু</text>
    </g>
  </g>

  <rect x="1" y="1" width="1198" height="358" rx="24" fill="none" stroke="{stroke_frame}" stroke-width="1.5"/>
</svg>
'''


def make_typing_demo(mode: str) -> str:
    dark = mode == "dark"
    pfx = "td" if dark else "tl"
    bg = "#0f141c" if dark else "#f8fafc"
    header = "#161c26" if dark else "#eef2f6"
    card = "#161c26" if dark else "#ffffff"
    border = "#283244" if dark else "#cbd5e1"
    fg = "#f3f4f6" if dark else "#0f172a"
    muted = "#9ca3af" if dark else "#475569"
    accent = "#10b981" if dark else "#2563eb"
    accent_op = "0.16" if dark else "0.10"
    accent_text = "#6ee7b7" if dark else "#1d4ed8"
    chip_bg = "#1f2735" if dark else "#f1f5f9"
    on_accent = "#042f2e" if dark else "#ffffff"

    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 276" width="960" height="276" role="img" aria-label="Animated preview of Shadhin phonetic typing, non-forcing suggestions, and mode switching">
  <defs>
    <style>
      .{pfx}-row1 {{ animation: {pfx}-hl1 9s ease-in-out infinite; }}
      .{pfx}-row2 {{ animation: {pfx}-hl2 9s ease-in-out infinite; }}
      .{pfx}-row3 {{ animation: {pfx}-hl3 9s ease-in-out infinite; }}
      .{pfx}-bar  {{ animation: {pfx}-progress 9s linear infinite; transform-origin: 0px 0px; }}
      @keyframes {pfx}-hl1 {{
        0%, 30% {{ opacity: 1; stroke: {accent}; stroke-width: 1.8; }}
        35%, 95% {{ opacity: 0.72; stroke: {border}; stroke-width: 1.2; }}
        100% {{ opacity: 1; stroke: {accent}; stroke-width: 1.8; }}
      }}
      @keyframes {pfx}-hl2 {{
        0%, 30% {{ opacity: 0.72; stroke: {border}; stroke-width: 1.2; }}
        34%, 63% {{ opacity: 1; stroke: {accent}; stroke-width: 1.8; }}
        68%, 100% {{ opacity: 0.72; stroke: {border}; stroke-width: 1.2; }}
      }}
      @keyframes {pfx}-hl3 {{
        0%, 63% {{ opacity: 0.72; stroke: {border}; stroke-width: 1.2; }}
        67%, 96% {{ opacity: 1; stroke: {accent}; stroke-width: 1.8; }}
        100% {{ opacity: 0.72; stroke: {border}; stroke-width: 1.2; }}
      }}
      @keyframes {pfx}-progress {{
        0% {{ transform: scaleX(0.02); }}
        100% {{ transform: scaleX(1); }}
      }}
      @media (prefers-reduced-motion: reduce) {{
        .{pfx}-row1, .{pfx}-row2, .{pfx}-row3, .{pfx}-bar {{ animation: none !important; opacity: 1 !important; }}
      }}
    </style>
  </defs>

  <rect x="1" y="1" width="958" height="274" rx="18" fill="{bg}" stroke="{border}" stroke-width="1.5"/>
  <!-- Window Bar -->
  <path d="M1 19 Q1 1 19 1 H941 Q959 1 959 19 V44 H1 Z" fill="{header}"/>
  <line x1="1" y1="44" x2="959" y2="44" stroke="{border}" stroke-width="1"/>
  <circle cx="24" cy="23" r="5.5" fill="#ef4444"/>
  <circle cx="42" cy="23" r="5.5" fill="#f59e0b"/>
  <circle cx="60" cy="23" r="5.5" fill="#22c55e"/>
  <text x="480" y="27.5" text-anchor="middle" font-family="{FONT_SANS}" font-size="12.5" font-weight="600" fill="{muted}">Shadhin Interactive Typing Showcase · 100% Offline (No Cloud Calls)</text>
  <rect class="{pfx}-bar" x="1" y="42.5" width="958" height="2" fill="{accent}"/>

  <!-- Row 1: Smart Phonetic + Dari -->
  <g transform="translate(22, 60)">
    <rect class="{pfx}-row1" x="0" y="0" width="916" height="58" rx="12" fill="{card}" stroke="{accent}" stroke-width="1.8"/>
    <rect x="14" y="14" width="232" height="30" rx="8" fill="{chip_bg}"/>
    <text x="26" y="34" font-family="{FONT_MONO}" font-size="14" fill="{fg}">amar sOnar bangla.</text>
    <text x="264" y="35" font-family="{FONT_SANS}" font-size="18" fill="{accent}">→</text>
    <text x="294" y="36" font-family="{FONT_BN}" font-size="20" font-weight="700" fill="{fg}">আমার সোনার বাংলা।</text>
    <rect x="698" y="15" width="202" height="28" rx="14" fill="{accent}" fill-opacity="{accent_op}"/>
    <text x="799" y="33.5" text-anchor="middle" font-family="{FONT_SANS}" font-size="12" font-weight="600" fill="{accent_text}">Avro Phonetic + Dari</text>
  </g>

  <!-- Row 2: Non-forcing Literal #1 -->
  <g transform="translate(22, 130)">
    <rect class="{pfx}-row2" x="0" y="0" width="916" height="58" rx="12" fill="{card}" stroke="{border}" stroke-width="1.2"/>
    <rect x="14" y="14" width="110" height="30" rx="8" fill="{chip_bg}"/>
    <text x="69" y="34" text-anchor="middle" font-family="{FONT_MONO}" font-size="14" fill="{fg}">sonni</text>
    <text x="142" y="35" font-family="{FONT_SANS}" font-size="18" fill="{accent}">→</text>
    <rect x="172" y="12" width="112" height="34" rx="9" fill="{accent}"/>
    <text x="228" y="34.5" text-anchor="middle" font-family="{FONT_BN}" font-size="16" font-weight="700" fill="{on_accent}">1. সন্নি</text>
    <rect x="296" y="12" width="102" height="34" rx="9" fill="{chip_bg}"/>
    <text x="347" y="34.5" text-anchor="middle" font-family="{FONT_BN}" font-size="16" font-weight="600" fill="{fg}">2. সনি</text>
    <rect x="410" y="12" width="102" height="34" rx="9" fill="{chip_bg}"/>
    <text x="461" y="34.5" text-anchor="middle" font-family="{FONT_BN}" font-size="16" font-weight="600" fill="{fg}">3. শনি</text>
    <rect x="524" y="12" width="136" height="34" rx="9" fill="{chip_bg}"/>
    <text x="592" y="34.5" text-anchor="middle" font-family="{FONT_BN}" font-size="15.5" font-weight="600" fill="{muted}">4. সন্নিবেশিত</text>
    <rect x="698" y="15" width="202" height="28" rx="14" fill="{accent}" fill-opacity="{accent_op}"/>
    <text x="799" y="33.5" text-anchor="middle" font-family="{FONT_SANS}" font-size="12" font-weight="600" fill="{accent_text}">Suggest, Never Force</text>
  </g>

  <!-- Row 3: Color Emoji & Toast -->
  <g transform="translate(22, 200)">
    <rect class="{pfx}-row3" x="0" y="0" width="916" height="58" rx="12" fill="{card}" stroke="{border}" stroke-width="1.2"/>
    <rect x="14" y="14" width="142" height="30" rx="8" fill="{chip_bg}"/>
    <text x="85" y="34" text-anchor="middle" font-family="{FONT_MONO}" font-size="14" fill="{fg}">bhalobasha</text>
    <text x="174" y="35" font-family="{FONT_SANS}" font-size="18" fill="{accent}">→</text>
    <rect x="204" y="12" width="136" height="34" rx="9" fill="{accent}"/>
    <text x="272" y="34.5" text-anchor="middle" font-family="{FONT_BN}" font-size="16" font-weight="700" fill="{on_accent}">1. ভালোবাসা</text>
    <rect x="352" y="12" width="76" height="34" rx="9" fill="{chip_bg}"/>
    <!-- Crisp vector heart badge (renders identically even without emoji fonts) -->
    <text x="369" y="34.5" font-family="{FONT_SANS}" font-size="13.5" font-weight="600" fill="{muted}">2.</text>
    <path d="M399 24.5 c-2.3-3.4-7.5-2.6-7.5 1.8 0 3.7 7.5 8.1 7.5 8.1 s7.5-4.4 7.5-8.1 c0-4.4-5.2-5.2-7.5-1.8 Z" fill="#f43f5e"/>
    <!-- Transient Toast Preview -->
    <rect x="444" y="13" width="196" height="32" rx="16" fill="{chip_bg}" stroke="{accent}" stroke-width="1.1"/>
    <circle cx="464" cy="29" r="4.5" fill="{accent}"/>
    <text x="550" y="33.5" text-anchor="middle" font-family="{FONT_BN}" font-size="12.5" font-weight="700" fill="{fg}">F12 · বাংলা মোড</text>
    <rect x="698" y="15" width="202" height="28" rx="14" fill="{accent}" fill-opacity="{accent_op}"/>
    <text x="799" y="33.5" text-anchor="middle" font-family="{FONT_SANS}" font-size="12" font-weight="600" fill="{accent_text}">Color Emoji + Toast</text>
  </g>
</svg>
'''


def make_themes_strip(themes: list[tuple[str, str, str, str, str, str, str, str, str]]) -> str:
    cards = []
    w, gap, start_x = 178, 12, 11
    for i, (name, sub, bg, surf, acc, sec, fg, mut, brd) in enumerate(themes):
        x = start_x + i * (w + gap)
        cards.append(
            f'''
    <g transform="translate({x}, 10)">
      <rect x="0" y="0" width="{w}" height="146" rx="14" fill="{bg}" stroke="{brd}" stroke-width="1.5"/>
      <!-- Mini Window Header -->
      <rect x="12" y="12" width="{w - 24}" height="46" rx="9" fill="{surf}" stroke="{brd}" stroke-width="1"/>
      <rect x="20" y="21" width="52" height="10" rx="5" fill="{acc}"/>
      <circle cx="{w - 30}" cy="26" r="5" fill="{sec}"/>
      <rect x="20" y="38" width="96" height="7" rx="3.5" fill="{mut}" opacity="0.55"/>
      <!-- Swatch Dots -->
      <circle cx="24" cy="80" r="9" fill="{acc}" stroke="{brd}" stroke-width="0.8"/>
      <circle cx="48" cy="80" r="9" fill="{sec}" stroke="{brd}" stroke-width="0.8"/>
      <circle cx="72" cy="80" r="9" fill="{surf}" stroke="{brd}" stroke-width="1"/>
      <circle cx="96" cy="80" r="9" fill="{fg}" stroke="{brd}" stroke-width="0.8"/>
      <text x="{w - 14}" y="84" text-anchor="end" font-family="{FONT_MONO}" font-size="10.5" fill="{mut}">{acc}</text>
      <!-- Label -->
      <text x="14" y="116" font-family="{FONT_SANS}" font-size="13.5" font-weight="700" fill="{fg}">{name}</text>
      <text x="14" y="133" font-family="{FONT_SANS}" font-size="11" fill="{mut}">{sub}</text>
    </g>'''
        )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 166" width="960" height="166" '
        'role="img" aria-label="Five Shadhin desktop themes: Graphite Dark, Avro Classic Blue, '
        'Emerald Bangla, Daylight Paper, and Custom Theme">'
        + "".join(cards)
        + "\n</svg>\n"
    )


def make_avro_keymap(mode: str) -> str:
    dark = mode == "dark"
    bg = "#0f141c" if dark else "#f8fafc"
    border = "#283244" if dark else "#cbd5e1"
    tile_bg = "#161c26" if dark else "#ffffff"
    tile_border = "#2c3648" if dark else "#cbd5e1"
    key_bg = "#0f172a" if dark else "#eff6ff"
    key_border = "#10b981" if dark else "#2563eb"
    key_fg = "#6ee7b7" if dark else "#1d4ed8"
    fg = "#f3f4f6" if dark else "#0f172a"
    muted = "#9ca3af" if dark else "#475569"
    pairs = [
        ("o / O", "অ · ও / ো"),
        ("i / I", "ই / ি · ঈ / ী"),
        ("u / U", "উ / ু · ঊ / ূ"),
        ("t / T", "ত · ট"),
        ("d / D", "দ · ড"),
        ("n / N", "ন · ণ"),
        ("s / S / Sh", "স · শ · ষ"),
        ("r / R / Rh", "র · ড় · ঢ়"),
        ("y / Y", "য় (ctx) · য়"),
        ("j / J", "জ · জ়"),
        ("Z", "্য (জ-ফলা)"),
        ("Ng / NG", "ঙ · ঞ"),
    ]
    cw, ch, gx, gy, start_x, start_y = 222, 54, 12, 10, 18, 48
    tiles = []
    for idx, (keys, out) in enumerate(pairs):
        r, c = divmod(idx, 4)
        x, y = start_x + c * (cw + gx), start_y + r * (ch + gy)
        tiles.append(
            f'''
    <g transform="translate({x}, {y})">
      <rect x="0" y="0" width="{cw}" height="{ch}" rx="11" fill="{tile_bg}" stroke="{tile_border}" stroke-width="1.2"/>
      <rect x="10" y="11" width="88" height="32" rx="7" fill="{key_bg}" stroke="{key_border}" stroke-opacity="0.55" stroke-width="1.1"/>
      <text x="54" y="31.5" text-anchor="middle" font-family="{FONT_MONO}" font-size="12" font-weight="700" fill="{key_fg}">{keys}</text>
      <text x="160" y="32" text-anchor="middle" font-family="{FONT_BN}" font-size="13" font-weight="600" fill="{fg}">{out}</text>
    </g>'''
        )
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 246" width="960" height="246" role="img" aria-label="Avro Phonetic case-sensitive key contrast chart">
  <rect x="1" y="1" width="958" height="244" rx="18" fill="{bg}" stroke="{border}" stroke-width="1.5"/>
  <text x="22" y="30" font-family="{FONT_SANS}" font-size="14" font-weight="700" fill="{fg}">Case-Sensitive Avro Phonetic Key Contrasts</text>
  <text x="938" y="30" text-anchor="end" font-family="{FONT_SANS}" font-size="11.5" fill="{muted}">All other uppercase letters fold to lowercase automatically</text>{"".join(tiles)}
</svg>
'''


def make_divider(mode: str) -> str:
    dark = mode == "dark"
    pfx = "dvd" if dark else "dvl"
    c1 = "#10b981" if dark else "#2563eb"
    c2 = "#6366f1" if dark else "#0d9488"
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 24" width="1200" height="24" role="presentation" aria-hidden="true">
  <defs>
    <linearGradient id="{pfx}-line" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="{c1}" stop-opacity="0"/>
      <stop offset="28%" stop-color="{c1}" stop-opacity="0.7"/>
      <stop offset="50%" stop-color="{c2}" stop-opacity="0.9"/>
      <stop offset="72%" stop-color="{c1}" stop-opacity="0.7"/>
      <stop offset="100%" stop-color="{c1}" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <path d="M0 12 Q300 4 600 12 T1200 12" fill="none" stroke="url(#{pfx}-line)" stroke-width="2" stroke-linecap="round"/>
  <circle cx="600" cy="12" r="3.5" fill="{c1}" opacity="0.95"/>
</svg>
'''


def _unescape_rust_str(raw: str) -> str:
    def _uni(m: re.Match[str]) -> str:
        return chr(int(m.group(1), 16))

    s = re.sub(r"\\u\{([0-9a-fA-F]+)\}", _uni, raw)
    return s.replace("\\\\", "\\").replace('\\"', '"').replace("\\'", "'")


def extract_fixed_layout_map(fn_name: str) -> dict[str, str]:
    """Parse exact ASCII -> Unicode NFC mappings from a layout function in layout/mod.rs."""
    src = LAYOUTS_RS.read_text(encoding="utf-8")
    sig = f"fn {fn_name}(ch: char)"
    start = src.find(sig)
    if start < 0:
        raise RuntimeError(f"Could not locate {sig} in layout/mod.rs")
    body_start = src.find("{", start)
    depth = 0
    end = body_start
    for idx in range(body_start, len(src)):
        c = src[idx]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                end = idx
                break
    body = src[body_start : end + 1]
    mapping: dict[str, str] = {}
    for m in re.finditer(r"'(\\.|[^'\\])'\s*=>\s*Some\(\"((?:\\.|[^\"\\])*)\"\)", body):
        raw_k, raw_v = m.group(1), m.group(2)
        key = raw_k[1:] if raw_k.startswith("\\") else raw_k
        val = unicodedata.normalize("NFC", _unescape_rust_str(raw_v))
        mapping[key] = val
    if not mapping:
        raise RuntimeError(f"Parsed zero key mappings from {fn_name}")
    return mapping


ANSI_ROWS: tuple[tuple[tuple[str, str | None], ...], ...] = (
    (
        ("`", "~"),
        ("1", "!"),
        ("2", "@"),
        ("3", "#"),
        ("4", "$"),
        ("5", "%"),
        ("6", "^"),
        ("7", "&"),
        ("8", "*"),
        ("9", "("),
        ("0", ")"),
        ("-", "_"),
        ("=", "+"),
    ),
    (
        ("q", "Q"),
        ("w", "W"),
        ("e", "E"),
        ("r", "R"),
        ("t", "T"),
        ("y", "Y"),
        ("u", "U"),
        ("i", "I"),
        ("o", "O"),
        ("p", "P"),
        ("[", "{"),
        ("]", "}"),
        ("\\", "|"),
    ),
    (
        ("a", "A"),
        ("s", "S"),
        ("d", "D"),
        ("f", "F"),
        ("g", "G"),
        ("h", "H"),
        ("j", "J"),
        ("k", "K"),
        ("l", "L"),
        (";", ":"),
        ("'", '"'),
    ),
    (
        ("z", "Z"),
        ("x", "X"),
        ("c", "C"),
        ("v", "V"),
        ("b", "B"),
        ("n", "N"),
        ("m", "M"),
        (",", "<"),
        (".", ">"),
        ("/", "?"),
    ),
)

_VOWELS_AND_KARS = set("অআইঈউঊঋএঐওঔািীুূৃেৈোৌ")
_SIGNS_AND_DIGITS = set("০১২৩৪৫৬৭৮৯ঁংঃৎ।॥৳")
_LINK_OUTPUTS = {"\u09cd", "\u09b0\u09cd", "\u09cd\u09b0", "\u09cd\u09af", "\u200d", "\u200c"}


def _glyph_label(val: str) -> str:
    if val == "\u200d":
        return "ZWJ"
    if val == "\u200c":
        return "ZWNJ"
    if val == "\u09cd":
        return "্"
    if val == "\u09b0\u09cd":
        return "র্"
    if val == "\u09cd\u09b0":
        return "্র"
    if val == "\u09cd\u09af":
        return "্য"
    return val


def _role_class(norm_val: str, shift_val: str) -> str:
    if norm_val in _LINK_OUTPUTS or shift_val in _LINK_OUTPUTS:
        return "lk"
    if norm_val and all(ch in _VOWELS_AND_KARS for ch in norm_val):
        return "vw"
    if norm_val and all(ch in _SIGNS_AND_DIGITS for ch in norm_val):
        return "sg"
    return "cn"


def make_fixed_keymap_svg(
    title: str,
    subtitle: str,
    map_dict: dict[str, str],
    mode: str,
    aria_label: str,
) -> str:
    dark = mode == "dark"
    bg = "#0f141c" if dark else "#f8fafc"
    brd = "#283244" if dark else "#cbd5e1"
    fg = "#f3f4f6" if dark else "#0f172a"
    mut = "#94a3b8" if dark else "#64748b"
    pill_bg = "#111827" if dark else "#e2e8f0"
    pill_fg = "#64748b" if dark else "#475569"
    cn_bg, cn_brd = ("#161c26", "#2c3648") if dark else ("#ffffff", "#cbd5e1")
    vw_bg, vw_brd = ("#111e33", "#3b82f6") if dark else ("#eff6ff", "#60a5fa")
    lk_bg, lk_brd = ("#0d2621", "#10b981") if dark else ("#ecfdf5", "#10b981")
    sg_bg, sg_brd = ("#251e12", "#f59e0b") if dark else ("#fffbeb", "#f59e0b")
    sh_fg = "#6ee7b7" if dark else "#047857"
    vw_fg = "#93c5fd" if dark else "#1d4ed8"
    sg_fg = "#fcd34d" if dark else "#b45309"

    pfx = f"{title[:2].lower()}{mode[0]}"
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 326" width="960" height="326" role="img" aria-label="{xml_escape(aria_label)}">',
        "<defs><style>"
        f".{pfx}-cn{{fill:{cn_bg};stroke:{cn_brd};stroke-width:1.1}}"
        f".{pfx}-vw{{fill:{vw_bg};stroke:{vw_brd};stroke-width:1.1}}"
        f".{pfx}-lk{{fill:{lk_bg};stroke:{lk_brd};stroke-width:1.25}}"
        f".{pfx}-sg{{fill:{sg_bg};stroke:{sg_brd};stroke-width:1.1}}"
        f".{pfx}-p{{fill:{pill_bg};stroke:{brd};stroke-width:1}}"
        f".{pfx}-a{{font-family:{FONT_MONO};font-size:9.5px;fill:{mut}}}"
        f".{pfx}-n{{font-family:{FONT_BN};font-size:16px;font-weight:700;fill:{fg}}}"
        f".{pfx}-s{{font-family:{FONT_BN};font-size:12px;font-weight:600;fill:{sh_fg}}}"
        f".{pfx}-m{{font-family:{FONT_SANS};font-size:10px;font-weight:600;fill:{pill_fg}}}"
        "</style></defs>",
        f'<rect x="1" y="1" width="958" height="324" rx="18" fill="{bg}" stroke="{brd}" stroke-width="1.5"/>',
        f'<text x="20" y="29" font-family="{FONT_SANS}" font-size="14" font-weight="700" fill="{fg}">{xml_escape(title)}</text>',
        f'<text x="940" y="29" text-anchor="end" font-family="{FONT_SANS}" font-size="11.5" fill="{mut}">{xml_escape(subtitle)}</text>',
    ]

    unit, gap, key_h, row_gap, top_y = 62, 4, 54, 6, 46
    row_specs = (
        (None, 0, 18, unit, ("⌫", 876, 64)),
        (("Tab", 18, 34), 0, 56, unit, None),
        (("Caps", 18, 50), 0, 72, unit, ("Enter", 798, 142)),
        (("Shift", 18, 82), 0, 104, unit, ("Shift", 764, 176)),
    )
    for r_idx, row in enumerate(ANSI_ROWS):
        y = top_y + r_idx * (key_h + row_gap)
        left_pill, _, start_x, kw, right_pill = row_specs[r_idx]
        if left_pill:
            lbl, px, pw = left_pill
            parts.append(
                f'<rect class="{pfx}-p" x="{px}" y="{y}" width="{pw}" height="{key_h}" rx="7"/>'
                f'<text class="{pfx}-m" x="{px + pw / 2:.1f}" y="{y + 31}" text-anchor="middle">{xml_escape(lbl)}</text>'
            )
        x = start_x
        for k_idx, (norm_k, shift_k) in enumerate(row):
            w = 92 if (r_idx == 1 and k_idx == 12) else kw
            n_raw = map_dict.get(norm_k, "")
            s_raw = map_dict.get(shift_k, "") if shift_k else ""
            n_lbl = _glyph_label(n_raw)
            s_lbl = _glyph_label(s_raw)
            cls = _role_class(n_raw, s_raw)
            n_font = "10.5px" if len(n_lbl) >= 3 else "16px"
            s_font = "9.5px" if len(s_lbl) >= 3 else "12px"
            n_fill = vw_fg if cls == "vw" else sg_fg if cls == "sg" else fg
            key_ascii = xml_escape(norm_k)
            parts.append(f'<g transform="translate({x},{y})">')
            parts.append(f'<rect class="{pfx}-{cls}" x="0" y="0" width="{w}" height="{key_h}" rx="7"/>')
            parts.append(f'<text class="{pfx}-a" x="6" y="13">{key_ascii}</text>')
            if s_lbl:
                parts.append(
                    f'<text class="{pfx}-s" x="{w - 6}" y="16" text-anchor="end" style="font-size:{s_font}">{xml_escape(s_lbl)}</text>'
                )
            if n_lbl:
                parts.append(
                    f'<text class="{pfx}-n" x="10" y="42" style="font-size:{n_font};fill:{n_fill}">{xml_escape(n_lbl)}</text>'
                )
            parts.append("</g>")
            x += w + gap
        if right_pill:
            lbl, px, pw = right_pill
            parts.append(
                f'<rect class="{pfx}-p" x="{px}" y="{y}" width="{pw}" height="{key_h}" rx="7"/>'
                f'<text class="{pfx}-m" x="{px + pw / 2:.1f}" y="{y + 31}" text-anchor="middle">{xml_escape(lbl)}</text>'
            )

    ly = 296
    legend = (
        (20, vw_bg, vw_brd, "Vowel / Kar"),
        (134, cn_bg, cn_brd, "Consonant"),
        (238, lk_bg, lk_brd, "Hasanta / Reph / Phala / ZWJ / ZWNJ"),
        (482, sg_bg, sg_brd, "Digits / Signs / Punctuation"),
    )
    for lx, lbg, lbrd, ltxt in legend:
        parts.append(f'<rect x="{lx}" y="{ly}" width="14" height="14" rx="4" fill="{lbg}" stroke="{lbrd}" stroke-width="1.2"/>')
        parts.append(f'<text x="{lx + 20}" y="{ly + 11}" font-family="{FONT_SANS}" font-size="11" fill="{mut}">{ltxt}</text>')
    parts.append(
        f'<text x="940" y="{ly + 11}" text-anchor="end" font-family="{FONT_SANS}" font-size="11" fill="{mut}">Bottom-left: Normal · Top-right: Shift · Strictly Unicode NFC</text>'
    )
    parts.append("</svg>\n")
    return "\n".join(parts)


def _fmt_md_key(ch: str) -> str:
    if ch == "`":
        return "<code>&#96;</code>"
    if ch == "|":
        return "<code>&#124;</code>"
    if ch == "\\":
        return "<code>&#92;</code>"
    return f"`{ch}`"


def _fmt_md_out(val: str) -> str:
    if not val:
        return "—"
    if val == "\u200d":
        return "`ZWJ` *(U+200D)*"
    if val == "\u200c":
        return "`ZWNJ` *(U+200C)*"
    if val == "\u09cd":
        return "`্` *(Hasanta / Link)*"
    if val == "\u09b0\u09cd":
        return "`র্` *(Reph)*"
    if val == "\u09cd\u09b0":
        return "`্র` *(r-phala)*"
    if val == "\u09cd\u09af":
        return "`্য` *(y-phala)*"
    return f"`{val}`"


def _key_note(norm_k: str, norm_v: str, shift_k: str | None, shift_v: str) -> str:
    notes: list[str] = []
    if "\u200d" in (norm_v, shift_v):
        notes.append("Joiner (e.g. র‍্যাব)")
    if "\u200c" in (norm_v, shift_v):
        notes.append("Non-joiner")
    if norm_v == "\u09cd" or shift_v == "\u09cd":
        notes.append("Conjunct linker")
    if "\u09b0\u09cd" in (norm_v, shift_v):
        notes.append("Built-in Reph")
    if "\u09cd\u09b0" in (norm_v, shift_v):
        notes.append("Built-in r-phala")
    if "\u09cd\u09af" in (norm_v, shift_v):
        notes.append("Built-in y-phala")
    if shift_v == "৳":
        notes.append("Taka symbol")
    if norm_v == "।" or shift_v == "।":
        notes.append("Bengali Dari")
    if shift_v == "॥":
        notes.append("Double Dari")
    if norm_v and norm_v in "০১২৩৪৫৬৭৮৯":
        notes.append("Bengali digit")
    return ", ".join(notes) if notes else "—"


def build_fixed_keymap_table(map_dict: dict[str, str]) -> str:
    row_names = ("Row 0 (Numbers)", "Row 1 (Top)", "Row 2 (Home)", "Row 3 (Bottom)")
    lines = [
        "| Row | Key | Normal | Shift Key | Shift | Notes |",
        "| :--- | :---: | :---: | :---: | :---: | :--- |",
    ]
    for r_idx, row in enumerate(ANSI_ROWS):
        for norm_k, shift_k in row:
            n_val = map_dict.get(norm_k, "")
            s_val = map_dict.get(shift_k, "") if shift_k else ""
            if not n_val and not s_val:
                continue
            sk_cell = _fmt_md_key(shift_k) if (shift_k and s_val) else "—"
            note = _key_note(norm_k, n_val, shift_k, s_val)
            lines.append(
                f"| {row_names[r_idx]} | {_fmt_md_key(norm_k)} | {_fmt_md_out(n_val)} | {sk_cell} | {_fmt_md_out(s_val)} | {note} |"
            )
    return "\n".join(lines)


def simulate_fixed_layout(keys: str, map_dict: dict[str, str]) -> str:
    return unicodedata.normalize("NFC", "".join(map_dict.get(ch, ch) for ch in keys))


def build_fixed_drills_table(
    layout_label: str,
    map_dict: dict[str, str],
    drills: tuple[tuple[str, str, str, str], ...],
) -> str:
    lines = [
        "| Level | Exact Key Sequence | Expected Output | Skill Practiced |",
        "| :---: | --- | :---: | --- |",
    ]
    for level, keys, expected, skill in drills:
        actual = simulate_fixed_layout(keys, map_dict)
        exp_nfc = unicodedata.normalize("NFC", expected)
        if actual != exp_nfc:
            raise RuntimeError(
                f"{layout_label} drill mismatch for {keys!r}: expected {exp_nfc!r}, got {actual!r}"
            )
        if "`" in keys or "|" in keys:
            escaped_keys = xml_escape(keys).replace("`", "&#96;").replace("|", "&#124;")
            key_cell = f"<code>{escaped_keys}</code>"
        else:
            key_cell = f"`{keys}`"
        lines.append(f"| {level} | {key_cell} | `{exp_nfc}` | {skill} |")
    return "\n".join(lines)


PROBHAT_DRILLS: tuple[tuple[str, str, str, str], ...] = (
    ("Beginner", "vmi", "আমি", "Independent `v` (`আ`) + `m` + `i` (`ি`)"),
    ("Beginner", "baLlaq[x", "বাংলাদেশ", "`L` (`ং`), `[` (`ে`), `x` (`শ`)"),
    ("Beginner", "vmar s]nar baLla.", "আমার সোনার বাংলা।", "`]` (`ো`) + `.` (`।`)"),
    ("Intermediate", "Bal]basa", "ভালোবাসা", "Shift `B` (`ভ`) + `]` (`ো`)"),
    ("Intermediate", "s/baQenfa", "স্বাধীনতা", "Conjunct `s/b` (`স্ব`), `Q` (`ধ`), `e` (`ী`)"),
    ("Intermediate", "ca>q quHK hTa*", "চাঁদ দুঃখ হঠাৎ", "`>` (`ঁ`), `H` (`ঃ`), `*` (`ৎ`)"),
    ("Advanced", "bij/&an", "বিজ্ঞান", "Conjunct `j/&` (`জ্ঞ`) using Shift `&` (`ঞ`)"),
    ("Advanced", "bix/bbiq/Zalz", "বিশ্ববিদ্যালয়", "Multiple conjuncts + `Z` (`য`) vs `z` (`য়`)"),
    ("Master", "r`/Zab $500", "র‍্যাব ৳৫০০", "ZWJ (<code>&#96;</code>) for `র‍্য` + Taka `$` + digits"),
)

JATIYA_DRILLS: tuple[tuple[str, str, str, str], ...] = (
    ("Beginner", "hfqVf", "বাংলা", "`h` (`ব`), `f` (`া`), `q` (`ং`), `V` (`ল`)"),
    ("Beginner", "lcM", "দেশ", "`l` (`দ`), `c` (`ে`), `M` (`শ`)"),
    ("Beginner", "nxbfv", "সোনার", "`n` (`স`), `x` (`ো`), `b` (`ন`), `v` (`র`)"),
    ("Intermediate", "HfVxhfnf", "ভালোবাসা", "Shift `H` (`ভ`), `V` (`ল`), `x` (`ো`)"),
    ("Intermediate", "hfqVflcMG", "বাংলাদেশ।", "Shift `G` emits Bengali Dari (`।`)"),
    ("Intermediate", "nghfLDbkf", "স্বাধীনতা", "Link key `g` (`্`) builds `স্ব`, Shift `D` (`ী`)"),
    ("Advanced", "hdugIfb", "বিজ্ঞান", "Link `g` + Shift `I` (`ঞ`) builds `জ্ঞ`"),
    ("Advanced", "rzZfjtdn", "প্র্যাকটিস", "Built-in `z` (`্র`) + `Z` (`্য`) phalas"),
    ("Master", "raKdhD FQgj jAm", "পৃথিবী অঙ্ক কর্ম", "`a` (`ৃ`), `Q` (`ঙ`), and built-in `A` (`র্` Reph)"),
)


def make_sylheti_keymap_svg(syl_map: dict[str, str], mode: str) -> str:
    dark = mode == "dark"
    bg = "#0f141c" if dark else "#f8fafc"
    brd = "#283244" if dark else "#cbd5e1"
    fg = "#f3f4f6" if dark else "#0f172a"
    mut = "#94a3b8" if dark else "#64748b"
    pill_bg = "#111827" if dark else "#e2e8f0"
    pill_fg = "#64748b" if dark else "#475569"
    cn_bg, cn_brd = ("#161c26", "#2c3648") if dark else ("#ffffff", "#cbd5e1")
    vw_bg, vw_brd = ("#111e33", "#3b82f6") if dark else ("#eff6ff", "#60a5fa")
    lk_bg, lk_brd = ("#0d2621", "#10b981") if dark else ("#ecfdf5", "#10b981")
    sg_bg, sg_brd = ("#251e12", "#f59e0b") if dark else ("#fffbeb", "#f59e0b")
    sh_fg = "#6ee7b7" if dark else "#047857"
    vw_fg = "#93c5fd" if dark else "#1d4ed8"
    sg_fg = "#fcd34d" if dark else "#b45309"

    pfx = f"sy{mode[0]}"
    vowel_keys = {"a", "e", "i", "o", "u"}
    link_keys = {"`", ",", "w", "y"}
    link_shift_keys = {"Z", "|"}
    sign_keys = set("0123456789.$|")

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 326" width="960" height="326" role="img" aria-label="Full 4-row Sylheti Phonetic (Syloti Nagri) QWERTY key guide diagram">',
        "<defs><style>"
        f".{pfx}-cn{{fill:{cn_bg};stroke:{cn_brd};stroke-width:1.1}}"
        f".{pfx}-vw{{fill:{vw_bg};stroke:{vw_brd};stroke-width:1.1}}"
        f".{pfx}-lk{{fill:{lk_bg};stroke:{lk_brd};stroke-width:1.25}}"
        f".{pfx}-sg{{fill:{sg_bg};stroke:{sg_brd};stroke-width:1.1}}"
        f".{pfx}-p{{fill:{pill_bg};stroke:{brd};stroke-width:1}}"
        f".{pfx}-a{{font-family:{FONT_MONO};font-size:9.5px;fill:{mut}}}"
        f".{pfx}-n{{font-family:{FONT_SYL};font-size:14.5px;font-weight:700;fill:{fg}}}"
        f".{pfx}-s{{font-family:{FONT_SYL};font-size:11.5px;font-weight:600;fill:{sh_fg}}}"
        f".{pfx}-m{{font-family:{FONT_SANS};font-size:10px;font-weight:600;fill:{pill_fg}}}"
        "</style></defs>",
        f'<rect x="1" y="1" width="958" height="324" rx="18" fill="{bg}" stroke="{brd}" stroke-width="1.5"/>',
        f'<text x="20" y="29" font-family="{FONT_SANS}" font-size="14" font-weight="700" fill="{fg}">Sylheti Phonetic (Syloti Nagri · U+A800–U+A82C)</text>',
        f'<text x="940" y="29" text-anchor="end" font-family="{FONT_SANS}" font-size="11.5" fill="{mut}">Link: ,, (꠆) · Pure Killer: ` (꠬) · Force O: Shift+O (ꠧ) · Jophola: Shift+Z</text>',
    ]

    unit, gap, key_h, row_gap, top_y = 62, 4, 54, 6, 46
    row_specs = (
        (None, 0, 18, unit, ("⌫", 876, 64)),
        (("Tab", 18, 34), 0, 56, unit, None),
        (("Caps", 18, 50), 0, 72, unit, ("Enter", 798, 142)),
        (("Shift", 18, 82), 0, 104, unit, ("Shift", 764, 176)),
    )
    for r_idx, row in enumerate(ANSI_ROWS):
        y = top_y + r_idx * (key_h + row_gap)
        left_pill, _, start_x, kw, right_pill = row_specs[r_idx]
        if left_pill:
            lbl, px, pw = left_pill
            parts.append(
                f'<rect class="{pfx}-p" x="{px}" y="{y}" width="{pw}" height="{key_h}" rx="7"/>'
                f'<text class="{pfx}-m" x="{px + pw / 2:.1f}" y="{y + 31}" text-anchor="middle">{xml_escape(lbl)}</text>'
            )
        x = start_x
        for k_idx, (norm_k, shift_k) in enumerate(row):
            w = 92 if (r_idx == 1 and k_idx == 12) else kw
            n_lbl = syl_map.get(norm_k, "")
            s_raw = syl_map.get(shift_k, "") if shift_k else ""
            s_lbl = s_raw if (s_raw and s_raw != n_lbl) else ""
            if norm_k in link_keys or (shift_k and shift_k in link_shift_keys):
                cls = "lk"
            elif norm_k in vowel_keys:
                cls = "vw"
            elif norm_k in sign_keys or (shift_k and shift_k in sign_keys):
                cls = "sg"
            else:
                cls = "cn"
            n_font = "10.5px" if len(n_lbl) >= 5 else "13px" if "/" in n_lbl else "15px"
            s_font = "10px" if len(s_lbl) >= 4 else "11.5px"
            n_fill = vw_fg if cls == "vw" else sg_fg if cls == "sg" else fg
            key_ascii = xml_escape(norm_k)
            parts.append(f'<g transform="translate({x},{y})">')
            parts.append(f'<rect class="{pfx}-{cls}" x="0" y="0" width="{w}" height="{key_h}" rx="7"/>')
            parts.append(f'<text class="{pfx}-a" x="6" y="13">{key_ascii}</text>')
            if s_lbl:
                parts.append(
                    f'<text class="{pfx}-s" x="{w - 6}" y="16" text-anchor="end" style="font-size:{s_font}">{xml_escape(s_lbl)}</text>'
                )
            if n_lbl:
                parts.append(
                    f'<text class="{pfx}-n" x="10" y="41" style="font-size:{n_font};fill:{n_fill}">{xml_escape(n_lbl)}</text>'
                )
            parts.append("</g>")
            x += w + gap
        if right_pill:
            lbl, px, pw = right_pill
            parts.append(
                f'<rect class="{pfx}-p" x="{px}" y="{y}" width="{pw}" height="{key_h}" rx="7"/>'
                f'<text class="{pfx}-m" x="{px + pw / 2:.1f}" y="{y + 31}" text-anchor="middle">{xml_escape(lbl)}</text>'
            )

    ly = 296
    legend = (
        (20, vw_bg, vw_brd, "Vowel / Matra"),
        (140, cn_bg, cn_brd, "Consonant (Shift differs when shown)"),
        (382, lk_bg, lk_brd, "Hasanta / Killer / Contextual / Jophola"),
        (648, sg_bg, sg_brd, "Digits / Signs / Marks"),
    )
    for lx, lbg, lbrd, ltxt in legend:
        parts.append(f'<rect x="{lx}" y="{ly}" width="14" height="14" rx="4" fill="{lbg}" stroke="{lbrd}" stroke-width="1.2"/>')
        parts.append(f'<text x="{lx + 20}" y="{ly + 11}" font-family="{FONT_SANS}" font-size="11" fill="{mut}">{ltxt}</text>')
    parts.append(
        f'<text x="940" y="{ly + 11}" text-anchor="end" font-family="{FONT_SANS}" font-size="11" fill="{mut}">Noto Sans Syloti Nagri</text>'
    )
    parts.append("</svg>\n")
    return "\n".join(parts)


def _syloti_key_note(norm_k: str, shift_k: str | None, n_val: str, s_val: str) -> str:
    notes: list[str] = []
    if norm_k == "o":
        notes.append("Inherent after C; Shift O forces ꠧ")
    elif norm_k == "s":
        notes.append("ꠡ #1; authentic ꠍ offered at #2+")
    elif norm_k == "c":
        notes.append("Shift C emits ꠍ (same as chh)")
    elif norm_k == "z":
        notes.append("Shift Z forces jophola (꠆ꠎ)")
    elif norm_k == "w":
        notes.append("Start: ꠅ, after C: ꠆ꠛ, else: ꠛ")
    elif norm_k == "y":
        notes.append("Start: ꠎ, after C: ꠆ꠎ, else: ꠄ")
    elif norm_k == "`":
        notes.append("Pure vowel killer (U+A82C)")
    elif norm_k == ",":
        notes.append("Type ,, for manual Hasanta (U+A806)")
    elif norm_k == ".":
        notes.append("Dari; type .` for literal ASCII dot")
    elif shift_k == "|":
        notes.append("Dot when pipe_to_dot=true; ꠨ when false; <code>&#124;&#124;</code> → ꠩")
    elif shift_k == "$":
        notes.append("Bangladeshi Taka symbol")
    elif norm_k in "0123456789":
        notes.append("Bengali digit (or 0–9 in ASCII mode)")
    elif norm_k == "r":
        notes.append("Shift R: ꠠ; rr before C: Reph (ꠞ꠆)")
    elif norm_k == "j":
        notes.append("Shift J: ꠏ (same as jh)")
    elif norm_k in ("k", "q"):
        notes.append("Shift K/Q: ꠈ (same as kh)")
    elif norm_k == "x":
        notes.append("Conjunct ꠇ꠆ꠡ (k + ꠆ + s)")
    elif n_val and s_val and n_val == s_val:
        notes.append("Case-insensitive")
    return ", ".join(notes) if notes else "—"


def build_syloti_keymap_table(syl_map: dict[str, str]) -> str:
    row_names = ("Row 0 (Numbers)", "Row 1 (Top)", "Row 2 (Home)", "Row 3 (Bottom)")
    lines = [
        "| Row | Key | Normal | Shift Key | Shift | Notes |",
        "| :--- | :---: | :---: | :---: | :---: | :--- |",
    ]
    for r_idx, row in enumerate(ANSI_ROWS):
        for norm_k, shift_k in row:
            n_val = syl_map.get(norm_k, "")
            s_val = syl_map.get(shift_k, "") if shift_k else ""
            if not n_val and not s_val:
                continue
            sk_cell = _fmt_md_key(shift_k) if (shift_k and s_val) else "—"
            note = _syloti_key_note(norm_k, shift_k, n_val, s_val)
            lines.append(
                f"| {row_names[r_idx]} | {_fmt_md_key(norm_k)} | {_fmt_md_out(n_val)} | {sk_cell} | {_fmt_md_out(s_val)} | {note} |"
            )
    return "\n".join(lines)


def build_syloti_conjuncts_table(
    conjuncts: list[tuple[str, str, str, str, str, str]],
    rules: list[tuple[str, str, tuple[str, ...]]],
    consts: dict[str, str],
) -> str:
    lines = [
        "| Conjunct | Roman Key | Components | Category | Example | Meaning |",
        "| :---: | :---: | :---: | :---: | :---: | --- |",
    ]
    for glyph, roman, components, category, example_syl, meaning in conjuncts:
        actual = simulate_syloti(roman, rules, consts)
        exp_nfc = unicodedata.normalize("NFC", glyph)
        if actual != exp_nfc:
            raise RuntimeError(
                f"Syloti conjunct mismatch for {roman!r}: expected {exp_nfc!r}, got {actual!r}"
            )
        lines.append(
            f"| `{exp_nfc}` | `{roman}` | {components} | {category} | `{example_syl}` | {meaning} |"
        )
    return "\n".join(lines)


SYLOTI_DRILLS: tuple[tuple[str, str, str, str], ...] = (
    ("Beginner", "ami", "ꠀꠝꠤ", "Word-start `a` (`ꠀ`) + `m` + `i` (`ꠤ`)"),
    ("Beginner", "bangla", "ꠛꠣꠋꠟꠣ", "Contextual `ng` emits `ꠋ` (`U+A80B`)"),
    ("Beginner", "amar sOnar bangla.", "ꠀꠝꠣꠞ ꠡꠧꠘꠣꠞ ꠛꠣꠋꠟꠣ।", "Capital `O` (`ꠧ`) + `.` (`।`)"),
    ("Beginner", "chiloTi", "ꠌꠤꠟꠐꠤ", "Lowercase `o` is inherent after consonants"),
    ("Intermediate", "chilOTi", "ꠌꠤꠟꠧꠐꠤ", "Uppercase `O` forces explicit `ꠧ` (`U+A827`)"),
    ("Intermediate", "CiloTi", "ꠍꠤꠟꠐꠤ", "Capital `C` (or `chh`) types authentic `ꠍ` directly"),
    ("Intermediate", "bOIshakh nOUka", "ꠛꠂꠡꠣꠈ ꠘꠧꠃꠇꠣ", "Diphthongs `OI` (`ꠂ`) and `OU` (`ꠧꠃ`)"),
    ("Intermediate", "kOI o OU", "ꠇꠂ ꠅ ꠅꠃ", "Post-consonant `OI` vs standalone `o` / `OU`"),
    ("Advanced", "kto koto k,,t", "ꠇ꠆ꠔ ꠇꠔ ꠇ꠆ꠔ", "Auto-virama vs inherent `o` vs manual `,,`"),
    ("Advanced", "shikkha bijNGan rlo", "ꠡꠤꠇ꠆ꠇꠣ ꠛꠤꠉ꠆ꠉꠣꠘ ꠞ꠆ꠟ", "`kkh`, `jNG` (`ꠉ꠆ꠉ`), and historic `rl` (`ꠞ꠆ꠟ`)"),
    ("Advanced", "arrko barta swadhinOta", "ꠀꠞ꠆ꠇ ꠛꠣꠞ꠆ꠔꠣ ꠡ꠆ꠛꠣꠗꠤꠘꠧꠔꠣ", "`rr` Reph, `r+t`, and `sw` (`ꠡ꠆ꠛ`)"),
    ("Master", "hoThat`` $2026 ami... ||", "ꠢꠑꠣꠔ꠬ ৳২০২৬ ꠀꠝꠤ… ꠩", "Pure killer <code>t&#96;&#96;</code> (`꠬`), Taka, digits, ellipsis, <code>&#124;&#124;</code> (`꠩`)"),
)


def build_syloti_drills_table(
    rules: list[tuple[str, str, tuple[str, ...]]],
    consts: dict[str, str],
    drills: tuple[tuple[str, str, str, str], ...],
) -> str:
    lines = [
        "| Level | Exact Key Sequence | Expected Output | Skill Practiced |",
        "| :---: | --- | :---: | --- |",
    ]
    for level, keys, expected, skill in drills:
        actual = simulate_syloti(keys, rules, consts)
        exp_nfc = unicodedata.normalize("NFC", expected)
        if actual != exp_nfc:
            raise RuntimeError(
                f"Syloti drill mismatch for {keys!r}: expected {exp_nfc!r}, got {actual!r}"
            )
        if "`" in keys or "|" in keys:
            escaped_keys = xml_escape(keys).replace("`", "&#96;").replace("|", "&#124;")
            key_cell = f"<code>{escaped_keys}</code>"
        else:
            key_cell = f"`{keys}`"
        lines.append(f"| {level} | {key_cell} | `{exp_nfc}` | {skill} |")
    return "\n".join(lines)


def build_svgs(
    word_count: int,
    conjunct_count: int,
    probhat_map: dict[str, str],
    jatiya_map: dict[str, str],
    syloti_map: dict[str, str],
) -> dict[str, str]:
    logo_paths = load_logo_inner_paths()
    themes = extract_themes()
    return {
        "hero-dark.svg": make_hero("dark", logo_paths, word_count, conjunct_count),
        "hero-light.svg": make_hero("light", logo_paths, word_count, conjunct_count),
        "typing-demo-dark.svg": make_typing_demo("dark"),
        "typing-demo-light.svg": make_typing_demo("light"),
        "themes-strip.svg": make_themes_strip(themes),
        "avro-keymap-dark.svg": make_avro_keymap("dark"),
        "avro-keymap-light.svg": make_avro_keymap("light"),
        "probhat-keymap-dark.svg": make_fixed_keymap_svg(
            "Probhat Fixed Layout (US QWERTY)",
            "Link: / · ZWJ: ` · ZWNJ: \\ · Dari: . · Taka: $",
            probhat_map,
            "dark",
            "Full 4-row Probhat Bengali keyboard layout diagram",
        ),
        "probhat-keymap-light.svg": make_fixed_keymap_svg(
            "Probhat Fixed Layout (US QWERTY)",
            "Link: / · ZWJ: ` · ZWNJ: \\ · Dari: . · Taka: $",
            probhat_map,
            "light",
            "Full 4-row Probhat Bengali keyboard layout diagram",
        ),
        "jatiya-keymap-dark.svg": make_fixed_keymap_svg(
            "National (Jatiya) Fixed Layout (US QWERTY)",
            "Link: g · Reph: A · r-phala: z · y-phala: Z · Dari: G",
            jatiya_map,
            "dark",
            "Full 4-row National Jatiya Bengali keyboard layout diagram",
        ),
        "jatiya-keymap-light.svg": make_fixed_keymap_svg(
            "National (Jatiya) Fixed Layout (US QWERTY)",
            "Link: g · Reph: A · r-phala: z · y-phala: Z · Dari: G",
            jatiya_map,
            "light",
            "Full 4-row National Jatiya Bengali keyboard layout diagram",
        ),
        "sylheti-keymap-dark.svg": make_sylheti_keymap_svg(syloti_map, "dark"),
        "sylheti-keymap-light.svg": make_sylheti_keymap_svg(syloti_map, "light"),
        "divider-dark.svg": make_divider("dark"),
        "divider-light.svg": make_divider("light"),
    }


def _fmt_code(tok: str) -> str:
    tok = tok.strip()
    return f"`` {tok} ``" if "`" in tok else f"`{tok}`"


def build_stats_en(words: int, layouts: int, conjuncts: int, emojis: int) -> str:
    return (
        "| Seed Lexicon | Unicode Layouts | Conjunct Catalog | Searchable Emojis | Global Hooks | Cloud Typing Calls |\n"
        "| :---: | :---: | :---: | :---: | :---: | :---: |\n"
        f"| **`{words:,}`** words | **`{layouts}`** layouts | **`{conjuncts}`** entries | **`{emojis}`** glyphs | **`0`** | **`0`** |"
    )


def build_stats_bn(words: int, layouts: int, conjuncts: int, emojis: int) -> str:
    return (
        "| বিল্ট-ইন শব্দভাণ্ডার | ইউনিকোড লেআউট | যুক্তবর্ণ তালিকা | ইমোজি | গ্লোবাল হুক | ক্লাউড টাইপিং কল |\n"
        "| :---: | :---: | :---: | :---: | :---: | :---: |\n"
        f"| **`{words:,}`** শব্দ | **`{layouts}`** টি | **`{conjuncts}`** টি | **`{emojis}`** টি | **`0`** | **`0`** |"
    )


def build_shortcuts_table(shortcuts: list[tuple[str, list[str]]]) -> str:
    lines = [
        "| Roman Input | Bengali Output | Roman Input | Bengali Output | Roman Input | Bengali Output |",
        "| :--- | :--- | :--- | :--- | :--- | :--- |",
    ]
    for i in range(0, len(shortcuts), 3):
        cells = []
        for k, targets in shortcuts[i : i + 3]:
            rendered = " / ".join(_fmt_code(t) for t in targets)
            cells.append(f"{_fmt_code(k)} | {rendered}")
        while len(cells) < 3:
            cells.append("— | —")
        lines.append("| " + " | ".join(cells) + " |")
    return "\n".join(lines)


def build_conjuncts_table(conjuncts: list[tuple[str, str, str, str]]) -> str:
    lines = [
        "| Conjunct | Breakdown | Phonetic Input | Examples |",
        "| :---: | --- | --- | --- |",
    ]
    for glyph, breakdown, phonetic, example in conjuncts:
        ph = " / ".join(_fmt_code(t) for t in re.split(r"\s*/\s*", phonetic.strip()))
        lines.append(f"| `{glyph}` | {breakdown} | {ph} | {example} |")
    return "\n".join(lines)


def build_screenshots_block(bn: bool = False) -> str:
    available = [
        (name, title_bn if bn else title_en, desc_bn if bn else desc_en)
        for name, title_en, desc_en, title_bn, desc_bn in SCREENSHOT_SLOTS
        if (SCREENSHOTS_DIR / name).is_file()
    ]
    if not available:
        return ""
    heading = "### স্ক্রিনশট গ্যালারি" if bn else "### Screenshots"
    lead = (
        "আধুনিক GPUI / `wgpu` ডেস্কটপ সঙ্গী ও Windows 11 Notepad-এ বাংলা ও সিলেটি নাগরী টাইপিংয়ের ঝলক।"
        if bn
        else "Real captures of Shadhin's GPUI / `wgpu` desktop companion and live Bengali & Syloti Nagri typing."
    )
    rows = [heading, "", lead, "", "<table>"]
    for i in range(0, len(available), 2):
        rows.append("  <tr>")
        for name, title, desc in available[i : i + 2]:
            rows.append(
                f'    <td width="50%" align="center" valign="top">'
                f'<img src="data/screenshots/{name}" alt="{title}" width="100%">'
                f'<br><strong>{title}</strong>'
                f'<br><sub>{desc}</sub></td>'
            )
        rows.append("  </tr>")
    rows.append("</table>")
    return "\n".join(rows)


def replace_marker(text: str, name: str, body: str) -> str:
    start = f"<!-- AUTO:{name}:START -->"
    end = f"<!-- AUTO:{name}:END -->"
    pattern = re.compile(re.escape(start) + r".*?" + re.escape(end), re.S)
    replacement = f"{start}\n{body}\n{end}" if body else f"{start}\n{end}"
    if not pattern.search(text):
        raise RuntimeError(f"Missing marker pair {start} ... {end}")
    return pattern.sub(lambda _: replacement, text, count=1)


def compute_expected_docs() -> tuple[str, str, dict[str, str], dict[str, int]]:
    words = extract_word_count()
    layouts = extract_layout_count()
    shortcuts = extract_shortcuts()
    conjuncts = extract_conjuncts()
    suffixes = extract_suffix_count()
    emojis = extract_emoji_count()
    probhat_map = extract_fixed_layout_map("probhat_map")
    jatiya_map = extract_fixed_layout_map("jatiya_map")
    syloti_words = extract_syloti_word_count()
    syloti_consts = extract_syloti_consts()
    syloti_rules = extract_syloti_rules(syloti_consts)
    syloti_hints = extract_syloti_fraction_hints()
    syloti_conjuncts = extract_syloti_conjuncts()
    syloti_map = extract_syloti_keycap_map()

    # Cross-check Indic fraction hints exist as expected & pipe_to_dot=false emits U+A828 (`꠨`).
    if not syloti_hints:
        raise RuntimeError("Missing INDIC_FRACTION_HINTS in syloti/mod.rs")
    if simulate_syloti("|", syloti_rules, syloti_consts, pipe_to_dot=False) != "꠨":
        raise RuntimeError("Expected `|` with pipe_to_dot=false to emit U+A828 (꠨)")
    if simulate_syloti("|", syloti_rules, syloti_consts, pipe_to_dot=True) != ".":
        raise RuntimeError("Expected `|` with pipe_to_dot=true to emit ASCII dot")

    svgs = build_svgs(words, len(conjuncts), probhat_map, jatiya_map, syloti_map)

    en = README_EN.read_text(encoding="utf-8")
    en = replace_marker(en, "STATS", build_stats_en(words, layouts, len(conjuncts), emojis))
    en = replace_marker(en, "SCREENSHOTS", build_screenshots_block(bn=False))
    en = replace_marker(en, "SHORTCUTS", build_shortcuts_table(shortcuts))
    en = replace_marker(en, "CONJUNCTS", build_conjuncts_table(conjuncts))
    en = replace_marker(en, "PROBHAT_KEYMAP", build_fixed_keymap_table(probhat_map))
    en = replace_marker(
        en, "PROBHAT_DRILLS", build_fixed_drills_table("Probhat", probhat_map, PROBHAT_DRILLS)
    )
    en = replace_marker(en, "JATIYA_KEYMAP", build_fixed_keymap_table(jatiya_map))
    en = replace_marker(
        en, "JATIYA_DRILLS", build_fixed_drills_table("Jatiya", jatiya_map, JATIYA_DRILLS)
    )
    en = replace_marker(en, "SYLOTI_KEYMAP", build_syloti_keymap_table(syloti_map))
    en = replace_marker(
        en,
        "SYLOTI_CONJUNCTS",
        build_syloti_conjuncts_table(syloti_conjuncts, syloti_rules, syloti_consts),
    )
    en = replace_marker(
        en,
        "SYLOTI_DRILLS",
        build_syloti_drills_table(syloti_rules, syloti_consts, SYLOTI_DRILLS),
    )
    en = re.sub(
        r"Complete \d+ Built-In Irregular Shortcuts",
        f"Complete {len(shortcuts)} Built-In Irregular Shortcuts",
        en,
    )
    en = re.sub(
        r"Complete \d+-Conjunct \(যুক্তবর্ণ\) Reference Table",
        f"Complete {len(conjuncts)}-Conjunct (যুক্তবর্ণ) Reference Table",
        en,
    )
    en = re.sub(
        r"Complete \d+ Syloti Nagri Conjuncts",
        f"Complete {len(syloti_conjuncts)} Syloti Nagri Conjuncts",
        en,
    )

    bn = README_BN.read_text(encoding="utf-8")
    bn = replace_marker(bn, "STATS_BN", build_stats_bn(words, layouts, len(conjuncts), emojis))
    bn = replace_marker(bn, "SCREENSHOTS_BN", build_screenshots_block(bn=True))

    counts = {
        "words": words,
        "layouts": layouts,
        "shortcuts": len(shortcuts),
        "conjuncts": len(conjuncts),
        "suffixes": suffixes,
        "emojis": emojis,
        "syloti_words": syloti_words,
        "syloti_conjuncts": len(syloti_conjuncts),
    }
    return en, bn, svgs, counts


def github_slugs(text: str) -> set[str]:
    in_fence = False
    slugs: set[str] = set()
    slug_counts: dict[str, int] = {}
    for line in text.splitlines():
        if line.startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence:
            continue
        hm = re.match(r"^(#{1,6})\s+(.*)$", line)
        if not hm:
            continue
        plain = re.sub(r"<[^>]+>", "", hm.group(2).strip()).replace("`", "")
        plain = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", plain)
        # Match GitHub's github-slugger behavior for ASCII + Bengali Unicode combining marks
        raw_slug = re.sub(r"[^\w\s\-\u0980-\u09ff]", "", plain.strip().lower(), flags=re.UNICODE)
        base = raw_slug.replace(" ", "-")
        cnt = slug_counts.get(base, 0)
        slug_counts[base] = cnt + 1
        slugs.add(base if cnt == 0 else f"{base}-{cnt}")
    return slugs


def validate_markdown(
    doc_path: Path,
    text: str,
    local_slugs: set[str],
    other_slugs: dict[str, set[str]],
    errors: list[str],
) -> None:
    label = doc_path.name
    if "PLACEHOLDER" in text:
        errors.append(f"{label}: unreplaced PLACEHOLDER found")
    if "tokens)" in text:
        errors.append(f"{label}: stray 'tokens)' annotation found")

    opens = len(re.findall(r"<details\b", text))
    closes = len(re.findall(r"</details>", text))
    if opens != closes:
        errors.append(f"{label}: unbalanced <details> ({opens} open vs {closes} close)")
    for m in re.finditer(r"<summary>(.*?)</summary>", text, re.S):
        if "`" in m.group(1):
            errors.append(f"{label}: raw backtick inside <summary>: {m.group(1)[:60]}")

    in_fence = False
    seen_h2: dict[str, int] = {}
    for idx, line in enumerate(text.splitlines(), 1):
        if line.startswith("```"):
            in_fence = not in_fence
            continue
        if not in_fence:
            hm = re.match(r"^##\s+(.*)$", line)
            if hm:
                title = hm.group(1).strip()
                if title in seen_h2:
                    errors.append(f"{label}: duplicate H2 '{title}' at line {idx}")
                seen_h2[title] = idx
    if in_fence:
        errors.append(f"{label}: unclosed fenced code block")

    no_code = re.sub(r"```.*?```", "", text, flags=re.S)
    for m in re.finditer(r"\[[^\]]+\]\(([^)]+)\)", no_code):
        target = m.group(1).strip()
        if target.startswith(("http://", "https://", "mailto:")):
            if "/releases/download/v" in target:
                errors.append(f"{label}: hardcoded versioned release URL: {target}")
            continue
        if target.startswith("#"):
            anc = target[1:]
            if anc not in local_slugs:
                errors.append(f"{label}: broken anchor #{anc}")
            continue
        path_part = urllib.parse.unquote(target.split("#", 1)[0])
        if path_part and not (ROOT / path_part).exists():
            errors.append(f"{label}: broken relative link: {target}")
        if "#" in target and path_part in other_slugs:
            anc = target.split("#", 1)[1]
            if anc not in other_slugs[path_part]:
                errors.append(f"{label}: broken cross-file anchor {path_part}#{anc}")

    for attr in ("src", "srcset"):
        for m in re.finditer(rf'{attr}="([^"]+)"', no_code):
            val = m.group(1).strip()
            if not val.startswith(("http://", "https://")) and not (ROOT / urllib.parse.unquote(val)).exists():
                errors.append(f"{label}: broken {attr} path: {val}")

    for m in re.finditer(r'href="#([^"]+)"', no_code):
        anc = m.group(1)
        if anc not in local_slugs:
            errors.append(f"{label}: broken HTML anchor #{anc}")


def validate_svgs(expected_svgs: dict[str, str], readme_en: str, errors: list[str]) -> None:
    if not ASSETS_DIR.exists():
        errors.append("Missing data/assets/ directory")
        return
    for name, expected_content in expected_svgs.items():
        path = ASSETS_DIR / name
        if not path.is_file():
            errors.append(f"Missing generated SVG: data/assets/{name}")
            continue
        actual = path.read_text(encoding="utf-8")
        if actual != expected_content:
            errors.append(f"SVG drift detected in data/assets/{name} (run `make docs-sync`)")
        size_bytes = len(actual.encode("utf-8"))
        if size_bytes > MAX_SVG_BYTES:
            errors.append(f"SVG exceeds 35 KB limit: {name} ({size_bytes} bytes)")
        if re.search(r"<script\b", actual, re.I):
            errors.append(f"Forbidden <script> tag in {name}")
        if "rgba(" in actual:
            errors.append(f"Non-SVG-1.1 rgba() color in {name}")
        if re.search(r'<(?:image|use)\b[^>]*(?:href|xlink:href)\s*=\s*["\']https?://', actual, re.I):
            errors.append(f"External http(s) ref in {name}")
        try:
            tree = ET.fromstring(actual)
        except ET.ParseError as exc:
            errors.append(f"Invalid XML in {name}: {exc}")
            continue
        if not tree.attrib.get("viewBox"):
            errors.append(f"Missing viewBox in {name}")
        if f"data/assets/{name}" not in readme_en:
            errors.append(f"Unreferenced SVG asset in README.md: data/assets/{name}")


def run_write() -> int:
    en, bn, svgs, counts = compute_expected_docs()
    ASSETS_DIR.mkdir(parents=True, exist_ok=True)
    for name, content in svgs.items():
        (ASSETS_DIR / name).write_text(content, encoding="utf-8", newline="\n")
    README_EN.write_text(en, encoding="utf-8", newline="\n")
    README_BN.write_text(bn, encoding="utf-8", newline="\n")
    print(
        f"Synced README.md, README.bn.md, and {len(svgs)} SVGs "
        f"(words={counts['words']:,}, layouts={counts['layouts']}, "
        f"shortcuts={counts['shortcuts']}, conjuncts={counts['conjuncts']}, "
        f"suffixes={counts['suffixes']}, emojis={counts['emojis']}, "
        f"syloti_words={counts['syloti_words']:,}, syloti_conjuncts={counts['syloti_conjuncts']})"
    )
    return 0


def run_check() -> int:
    expected_en, expected_bn, expected_svgs, counts = compute_expected_docs()
    actual_en = README_EN.read_text(encoding="utf-8")
    actual_bn = README_BN.read_text(encoding="utf-8")
    errors: list[str] = []

    if actual_en != expected_en:
        errors.append("README.md is out of sync with source catalogs (run `make docs-sync`)")
    if actual_bn != expected_bn:
        errors.append("README.bn.md is out of sync with source catalogs (run `make docs-sync`)")

    en_slugs = github_slugs(actual_en)
    bn_slugs = github_slugs(actual_bn)
    validate_markdown(README_EN, actual_en, en_slugs, {"README.bn.md": bn_slugs}, errors)
    validate_markdown(README_BN, actual_bn, bn_slugs, {"README.md": en_slugs}, errors)
    validate_svgs(expected_svgs, actual_en, errors)

    if "README.bn.md" not in actual_en:
        errors.append("README.md does not link to README.bn.md")

    print(
        f"Checked docs & {len(expected_svgs)} SVGs "
        f"(words={counts['words']:,}, layouts={counts['layouts']}, "
        f"shortcuts={counts['shortcuts']}, conjuncts={counts['conjuncts']}, "
        f"suffixes={counts['suffixes']}, emojis={counts['emojis']}, "
        f"syloti_words={counts['syloti_words']:,}, syloti_conjuncts={counts['syloti_conjuncts']})"
    )
    if errors:
        print("DOCS CHECK FAILED:")
        for err in errors:
            print("  -", err)
        return 1
    print("DOCS CHECK PASSED (0 errors)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Sync and validate Shadhin READMEs and SVG assets.")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true", help="Regenerate SVGs and AUTO blocks.")
    group.add_argument("--check", action="store_true", help="Verify SVGs, AUTO blocks, and links.")
    args = parser.parse_args()
    return run_write() if args.write else run_check()


if __name__ == "__main__":
    raise SystemExit(main())
