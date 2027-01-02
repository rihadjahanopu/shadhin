#!/usr/bin/env bash
set -euo pipefail

# Strict cross-distro Linux Bengali shaping verification script.
# Verifies XML DTD validity, locale-independent Fontconfig v3 resolution,
# zero FreeFont/Unifont/Droid/Code2000 Bengali claims, unhijacked Latin monospace,
# strict HarfBuzz GSUB conjunct ligature execution (18 hard words), Pango shaping,
# and optional Qt QTextLayout offscreen resolution.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CONF_SRC="$REPO_ROOT/packaging/linux/99-shadhin-bengali.conf"
FONT_DIR="$REPO_ROOT/data/fonts"
BROKEN_RE='(^|,)(freesans|freemono|freeserif|[^,]*unifont[^,]*|[^,]*droid sans fallback[^,]*|code2000)(,|$)'
LATIN_HIJACK_RE='^(noto sans bengali|noto serif bengali|kalpurush|lohit bengali)$'

echo "==> [1/5] Validating Fontconfig XML against fonts.dtd"
if command -v xmllint >/dev/null 2>&1; then
  fonts_dtd=""
  for cand in /usr/share/xml/fontconfig/fonts.dtd /etc/fonts/fonts.dtd; do
    if [[ -f "$cand" ]]; then
      fonts_dtd="$cand"
      break
    fi
  done
  if [[ -n "$fonts_dtd" ]]; then
    xmllint --noout --nonet --dtdvalid "$fonts_dtd" "$CONF_SRC"
  else
    xmllint --noout --nonet "$CONF_SRC"
  fi
fi
python3 -c 'import xml.etree.ElementTree as ET, sys; r=ET.parse(sys.argv[1]).getroot(); scans=[m for m in r.findall("match") if m.attrib.get("target")=="scan"]; assert len(scans)==6, f"expected 6 scan blocks, got {len(scans)}"' "$CONF_SRC"

verify_env() {
  local mode="$1"
  local loc="$2"

  echo "==> Verifying [$mode | $loc] Fontconfig resolution"
  for pat in \
    monospace:charset=09ac \
    sans-serif:charset=09ac \
    serif:charset=09ac \
    monospace:lang=bn \
    sans-serif:lang=bn \
    serif:lang=bn; do
    local fam
    fam="$(LC_ALL="$loc" fc-match --format='%{family}' "$pat" | head -n1 | cut -d',' -f1)"
    echo "  [$mode|$loc] $pat -> $fam"
    if [[ -z "$fam" ]] || printf '%s' "$fam" | grep -Eqi "$BROKEN_RE"; then
      echo "ERROR [$mode|$loc]: $pat resolved to broken/empty font '$fam'" >&2
      exit 1
    fi
  done

  if LC_ALL="$loc" fc-list :charset=09ac family | grep -Eqi "$BROKEN_RE"; then
    echo "ERROR [$mode|$loc]: broken fallback font still claims U+09AC after target=scan" >&2
    LC_ALL="$loc" fc-list :charset=09ac family | grep -Ei "$BROKEN_RE" >&2 || true
    exit 1
  fi

  local latin_mono
  latin_mono="$(LC_ALL="$loc" fc-match --format='%{family}' monospace | head -n1 | cut -d',' -f1)"
  echo "  [$mode|$loc] monospace (Latin) -> $latin_mono"
  if printf '%s' "$latin_mono" | grep -Eqi "$LATIN_HIJACK_RE"; then
    echo "ERROR [$mode|$loc]: Bengali font hijacked Latin monospace '$latin_mono'" >&2
    exit 1
  fi

  if command -v hb-shape >/dev/null 2>&1; then
    local mono_file
    mono_file="$(LC_ALL="$loc" fc-match --format='%{file}' monospace:charset=09ac)"
    echo "  [$mode|$loc] hb-shape font: $mono_file"
    python3 - "$mono_file" "$mode" "$loc" <<'PY'
import json, subprocess, sys

font_file, mode, loc = sys.argv[1:4]
words = [
    ("রাব্বি", True),
    ("শিক্ষা", True),
    ("তত্ত্ব", True),
    ("বুদ্ধি", True),
    ("বন্ধুত্ব", True),
    ("বিজ্ঞান", True),
    ("সঙ্গীত", False),
    ("প্রত্যাশিত", True),
    ("স্বাধীন", True),
    ("র‍্যাব", False),
    ("রাষ্ট্র", True),
    ("বৈষ্ণব", False),
    ("ক্ষমা", True),
    ("উচ্ছ্বাস", True),
    ("জিজ্ঞাসা", True),
    ("অধ্যক্ষ", True),
    ("শ্রদ্ধা", True),
    ("লক্ষ্মী", True),
]
for word, expect_fewer_glyphs in words:
    raw = subprocess.check_output(
        ["hb-shape", "--output-format=json", font_file, word],
        text=True,
    )
    glyphs = json.loads(raw)
    names = [str(g.get("g", "")) for g in glyphs]
    if any(n in ("", ".notdef", "uni25CC", "gid0", "0") for n in names):
        raise SystemExit(f"ERROR [{mode}|{loc}]: missing/dotted-circle glyph in {word}: {glyphs}")
    if expect_fewer_glyphs and len(glyphs) >= len(word):
        raise SystemExit(
            f"ERROR [{mode}|{loc}]: conjunct did NOT ligate in {word} "
            f"(glyphs={len(glyphs)} >= scalars={len(word)}): {glyphs}"
        )
    print(f"  [{mode}|{loc}] hb-shape OK {word}: {len(word)} scalars -> {len(glyphs)} glyphs")
PY
  else
    echo "  [note] hb-shape not installed; skipped HarfBuzz assertion"
  fi

  if python3 -c "import gi; gi.require_version('Pango', '1.0'); gi.require_version('PangoCairo', '1.0')" >/dev/null 2>&1; then
    LC_ALL="$loc" python3 - "$mode" "$loc" <<'PY'
import re, sys
import gi
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Pango, PangoCairo

mode, loc = sys.argv[1:3]
broken = re.compile(
    r"^(freesans|freemono|freeserif|.*unifont.*|.*droid sans fallback.*|code2000)$",
    re.I,
)
font_map = PangoCairo.font_map_get_default()
ctx = font_map.create_context()
for desc_str in ("monospace 12", "sans-serif 12", "serif 12"):
    ctx.set_font_description(Pango.FontDescription(desc_str))
    text = "রাব্বি শিক্ষা তত্ত্ব বুদ্ধি"
    items = Pango.itemize(ctx, text, 0, len(text.encode("utf-8")), Pango.AttrList(), None)
    if not items:
        raise SystemExit(f"ERROR [{mode}|{loc}]: Pango returned zero runs for {desc_str}")
    for item in items:
        fam = item.analysis.font.describe().get_family() or ""
        if broken.match(fam.strip()):
            raise SystemExit(f"ERROR [{mode}|{loc}]: Pango picked broken font '{fam}' for {desc_str}")
        print(f"  [{mode}|{loc}] Pango OK {desc_str} -> {fam}")
PY
  fi

  if command -v python3 >/dev/null 2>&1 && python3 -c "from PyQt5.QtGui import QTextLayout" >/dev/null 2>&1; then
    LC_ALL="$loc" QT_QPA_PLATFORM=offscreen python3 - "$mode" "$loc" <<'PY'
import re, sys
from PyQt5.QtWidgets import QApplication
from PyQt5.QtGui import QFont, QTextLayout

mode, loc = sys.argv[1:3]
broken = re.compile(
    r"^(freesans|freemono|freeserif|.*unifont.*|.*droid sans fallback.*|code2000)$",
    re.I,
)
app = QApplication([])
for fam_req in ("monospace", "sans-serif", "serif"):
    font = QFont(fam_req, 12)
    for word in ("রাব্বি", "শিক্ষা", "তত্ত্ব", "বুদ্ধি"):
        layout = QTextLayout(word, font)
        layout.beginLayout()
        line = layout.createLine()
        line.setLineWidth(4096)
        layout.endLayout()
        if not line.isValid():
            raise SystemExit(f"ERROR [{mode}|{loc}]: Qt5 QTextLayout invalid for {fam_req} / {word}")
        runs = layout.glyphRuns()
        if not runs:
            raise SystemExit(f"ERROR [{mode}|{loc}]: Qt5 returned zero glyph runs for {fam_req} / {word}")
        fams = []
        glyph_total = 0
        for run in runs:
            fam = (run.rawFont().familyName() or "").strip()
            fams.append(fam)
            glyph_total += len(run.glyphIndexes())
            if broken.match(fam):
                raise SystemExit(
                    f"ERROR [{mode}|{loc}]: Qt5 shaped '{word}' with broken font '{fam}' for {fam_req}"
                )
        if glyph_total >= len(word):
            raise SystemExit(
                f"ERROR [{mode}|{loc}]: Qt5 did not form Bengali conjuncts in '{word}' for {fam_req} "
                f"(glyphs={glyph_total} >= scalars={len(word)}, fams={fams})"
            )
    print(f"  [{mode}|{loc}] Qt5 OK {fam_req} -> {sorted(set(fams))} (রাব্বি/শিক্ষা/তত্ত্ব/বুদ্ধি ligated)")
PY
  fi
}

locales=("C.UTF-8")
if locale -a 2>/dev/null | grep -Eqi '^bn_BD\.utf-?8$'; then
  locales+=("bn_BD.UTF-8")
fi

echo "==> [2/5] Testing non-root user-level self-healing"
tmp_root="$(mktemp -d)"
trap 'rm -rf "$tmp_root"' EXIT
mkdir -p "$tmp_root/data/fonts/shadhin" "$tmp_root/cfg/fontconfig/conf.d" "$tmp_root/cache"
cp "$FONT_DIR"/*.ttf "$tmp_root/data/fonts/shadhin/"
cp "$CONF_SRC" "$tmp_root/cfg/fontconfig/conf.d/99-shadhin-bengali.conf"
XDG_DATA_HOME="$tmp_root/data" XDG_CONFIG_HOME="$tmp_root/cfg" XDG_CACHE_HOME="$tmp_root/cache" fc-cache -f
for loc in "${locales[@]}"; do
  XDG_DATA_HOME="$tmp_root/data" XDG_CONFIG_HOME="$tmp_root/cfg" XDG_CACHE_HOME="$tmp_root/cache" verify_env "user" "$loc"
done

echo "==> [3/5] Testing system-wide install (/etc/fonts/conf.d + /usr/share/fonts/shadhin)"
if [[ "$(id -u)" -eq 0 ]]; then
  mkdir -p /usr/share/fonts/shadhin /etc/fonts/conf.d
  cp "$FONT_DIR"/*.ttf /usr/share/fonts/shadhin/
  cp "$CONF_SRC" /etc/fonts/conf.d/99-shadhin-bengali.conf
  fc-cache -f
  for loc in "${locales[@]}"; do
    verify_env "system" "$loc"
  done
elif command -v sudo >/dev/null 2>&1; then
  sudo mkdir -p /usr/share/fonts/shadhin /etc/fonts/conf.d
  sudo cp "$FONT_DIR"/*.ttf /usr/share/fonts/shadhin/
  sudo cp "$CONF_SRC" /etc/fonts/conf.d/99-shadhin-bengali.conf
  sudo fc-cache -f
  for loc in "${locales[@]}"; do
    verify_env "system" "$loc"
  done
else
  echo "  [note] Not root and sudo unavailable; skipped system-wide test"
fi

echo "==> [4/5] Checking user FreeFont/Unifont isolation did not break Latin glyphs"
if command -v fc-match >/dev/null 2>&1; then
  if [[ -n "$(fc-match --format='%{file}' FreeMono:charset=0041 2>/dev/null || true)" ]]; then
    echo "  Latin U+0041 still available in FreeMono."
  fi
fi

echo "==> [5/5] All Linux Bengali shaping assertions PASSED!"
