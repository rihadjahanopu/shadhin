# ==============================================================================
# Shadhin — Unified Cross-Platform Build, Verification & Packaging Makefile
# ==============================================================================
# Targets cover core Rust workspace, FST dictionary generation, C-ABI FFI smoke
# checks, GPUI + wgpu desktop suite, Linux IBus/Wayland/Fcitx5, Windows TSF,
# macOS Universal IMK, safety/architecture audits, and license hygiene.
#
# Run `make` or `make help` for the full interactive command catalog.
# ==============================================================================

SHELL := /usr/bin/env bash
.SHELLFLAGS := -euo pipefail -c
.DEFAULT_GOAL := help
.DELETE_ON_ERROR:

# ------------------------------------------------------------------------------
# Host Detection & Toolchain Defaults
# ------------------------------------------------------------------------------
UNAME_S := $(shell uname -s 2>/dev/null || echo Unknown)
UNAME_M := $(shell uname -m 2>/dev/null || echo unknown)

ifeq ($(UNAME_S),Linux)
HOST_OS := Linux
SHLIB_EXT := so
EXE_EXT :=
SMOKE_LDFLAGS := -lpthread -ldl -lm
else ifeq ($(UNAME_S),Darwin)
HOST_OS := Darwin
SHLIB_EXT := dylib
EXE_EXT :=
SMOKE_LDFLAGS := -lpthread -ldl -lm
else
HOST_OS := Windows
SHLIB_EXT := dll
EXE_EXT := .exe
SMOKE_LDFLAGS := -lws2_32 -luserenv -lbcrypt -lntdll
endif

HOST_ARCH := $(UNAME_M)
PROJECT_VERSION := $(shell grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')
GIT_REV := $(shell git rev-parse --short HEAD 2>/dev/null || echo dev)

# ------------------------------------------------------------------------------
# Configuration Knobs (Overridable via `VAR=value`)
# ------------------------------------------------------------------------------
RELEASE ?= 0
ifeq ($(origin PROFILE), undefined)
ifneq ($(filter build-release install install-user dist deb build-fcitx5,$(MAKECMDGOALS)),)
PROFILE := release
else
PROFILE := debug
endif
endif
ifeq ($(RELEASE),1)
PROFILE := release
endif

ifneq ($(filter $(PROFILE),debug release),$(PROFILE))
$(error Invalid PROFILE='$(PROFILE)' (expected 'debug' or 'release'))
endif

V ?= 0
COLOR ?= auto
REQUIRE_GUI_LINK ?= 0

CARGO ?= cargo
RUSTFMT ?= rustfmt
CC ?= cc
CMAKE ?= cmake
PYTHON ?= python3
PKG_CONFIG ?= pkg-config
INSTALL ?= install

CARGO_TARGET ?=
CARGO_FLAGS ?=
FEATURES ?=

CARGO_PROFILE_FLAG := $(if $(filter release,$(PROFILE)),--release,)
CARGO_TARGET_FLAG := $(if $(CARGO_TARGET),--target $(CARGO_TARGET),)
CARGO_FEATURES_FLAG := $(if $(FEATURES),--features $(FEATURES),)

ifeq ($(V),1)
Q :=
CARGO_V := --verbose
else
Q := @
CARGO_V :=
MAKEFLAGS += --no-print-directory
endif

TARGET_SUBDIR := $(if $(CARGO_TARGET),$(CARGO_TARGET)/$(PROFILE),$(PROFILE))
TARGET_DIR := target/$(TARGET_SUBDIR)

# Paths & Artifacts
DICT_INPUT ?= data/bn_words.tsv
DICT_OUT ?= target/bn_seed.fst
FFI_HEADER_CORE := core/bangla-ffi/include/bangla_core.h
FFI_HEADER_MACOS := platforms/macos-imk/Sources/BanglaCBridge/include/bangla_core.h
FFI_STATIC_LIB := $(TARGET_DIR)/libbangla_ffi.a
FFI_SHARED_LIB := $(TARGET_DIR)/libbangla_ffi.$(SHLIB_EXT)
SMOKE_SRC := tests/ffi_smoke.c
SMOKE_BIN := target/ffi_smoke
FCITX5_BUILD_DIR ?= target/fcitx5-build
FCITX5_SYSROOT ?= .cache/fcitx5-sysroot
FCITX5_DEB_CACHE ?= .cache/fcitx5-debs
DIST_DIR ?= target/dist
ALLOW_NO_FCITX5 ?= 0

# Packaging / Installation Paths
DESTDIR ?=
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
LIBDIR ?= $(PREFIX)/lib
DATADIR ?= $(PREFIX)/share
INCLUDEDIR ?= $(PREFIX)/include

XDG_DATA_HOME ?= $(HOME)/.local/share
XDG_BIN_HOME ?= $(HOME)/.local/bin

# ------------------------------------------------------------------------------
# Shared Shell Helpers (Colors, Logging & Capability Probes)
# ------------------------------------------------------------------------------
define color_env
case "$(COLOR):$${NO_COLOR:-}:$${TERM:-}" in \
	never:*|*:?*:*) _C_B=""; _C_C=""; _C_G=""; _C_Y=""; _C_R=""; _C_D=""; _C_0="" ;; \
	always:*)       _C_B=$$'\033[1m'; _C_C=$$'\033[36m'; _C_G=$$'\033[32m'; _C_Y=$$'\033[33m'; _C_R=$$'\033[31m'; _C_D=$$'\033[2m'; _C_0=$$'\033[0m' ;; \
	*dumb*)         _C_B=""; _C_C=""; _C_G=""; _C_Y=""; _C_R=""; _C_D=""; _C_0="" ;; \
	*) if [ -t 1 ]; then _C_B=$$'\033[1m'; _C_C=$$'\033[36m'; _C_G=$$'\033[32m'; _C_Y=$$'\033[33m'; _C_R=$$'\033[31m'; _C_D=$$'\033[2m'; _C_0=$$'\033[0m'; else _C_B=""; _C_C=""; _C_G=""; _C_Y=""; _C_R=""; _C_D=""; _C_0=""; fi ;; \
esac
endef

define log_step
$(color_env); printf '%s[bangla]%s %s\n' "$$_C_C$$_C_B" "$$_C_0" "$(1)"
endef

define log_ok
$(color_env); printf '%s[ok]%s     %s\n' "$$_C_G$$_C_B" "$$_C_0" "$(1)"
endef

define log_warn
$(color_env); printf '%s[warn]%s   %s\n' "$$_C_Y$$_C_B" "$$_C_0" "$(1)"
endef

define probe_gui_link
if [ "$(HOST_OS)" = "Linux" ]; then \
	(echo 'int main(void){return 0;}' | $(CC) -x c - -lxcb -lxkbcommon -lxkbcommon-x11 -o /dev/null 2>/dev/null) || \
	($(PYTHON) -c 'import pathlib; dirs=[pathlib.Path(p) for p in ["/usr/lib/x86_64-linux-gnu","/lib/x86_64-linux-gnu","/usr/lib/aarch64-linux-gnu","/lib/aarch64-linux-gnu","/usr/lib64","/lib64","/usr/lib","/lib"]]; has=lambda *ns: any((d/n).exists() for d in dirs for n in ns); raise SystemExit(0 if (has("libxcb.so.1","libxcb.so") and has("libxkbcommon.so.0","libxkbcommon.so") and has("libxkbcommon-x11.so.0","libxkbcommon-x11.so")) else 1)'); \
else \
	true; \
fi
endef

define probe_fcitx5
{ \
	( \
		command -v $(CMAKE) >/dev/null 2>&1 && ( \
			$(PKG_CONFIG) --exists Fcitx5Core 2>/dev/null || \
			[ -d /usr/lib/x86_64-linux-gnu/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/aarch64-linux-gnu/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/cmake/Fcitx5Core ] || \
			[ -d /usr/local/lib/cmake/Fcitx5Core ] \
		) \
	) || ( \
		command -v g++ >/dev/null 2>&1 && ( \
			[ -d "$(FCITX5_SYSROOT)/usr/include/Fcitx5/Core" ] || \
			[ -d /usr/include/Fcitx5/Core ] \
		) \
	); \
}
endef

# ==============================================================================
##@ Overview & Diagnostics
# ==============================================================================

.PHONY: help
help: ## Show this categorized command reference
	$(Q)$(color_env); \
	printf "\n%sShadhin%s %s(v%s @ %s — %s/%s — profile: %s)%s\n" \
		"$$_C_B" "$$_C_0" "$$_C_D" "$(PROJECT_VERSION)" "$(GIT_REV)" "$(HOST_OS)" "$(HOST_ARCH)" "$(PROFILE)" "$$_C_0"; \
	printf "%sUsage:%s make <target> [PROFILE=debug|release] [RELEASE=1] [V=1] [PREFIX=/usr/local]\n" "$$_C_B" "$$_C_0"; \
	awk -v c_b="$$_C_B" -v c_c="$$_C_C" -v c_g="$$_C_G" -v c_d="$$_C_D" -v c_0="$$_C_0" ' \
		BEGIN { FS = ":.*## " } \
		/^##@ / { \
			printf "\n%s%s%s\n", c_b c_c, substr($$0, 5), c_0; \
			next; \
		} \
		/^[a-zA-Z0-9_.-]+:.*## / { \
			printf "  %s%-20s%s %s\n", c_g, $$1, c_0, $$2; \
		}' $(MAKEFILE_LIST); \
	printf "\n%sExamples:%s\n" "$$_C_B" "$$_C_0"; \
	printf "  %smake doctor%s                 Check host compilers, Linux -dev libs & targets\n" "$$_C_D" "$$_C_0"; \
	printf "  %smake ci%s                     Run full CI-parity checks, tests, smoke & audits\n" "$$_C_D" "$$_C_0"; \
	printf "  %smake build PROFILE=release%s  Build optimized workspace artifacts\n" "$$_C_D" "$$_C_0"; \
	printf "  %smake install-user%s           Install binaries & IBus/desktop entries to ~/.local\n\n" "$$_C_D" "$$_C_0"

.PHONY: info
info: ## Display resolved paths, OS, profile, and Cargo configuration
	$(Q)$(color_env); \
	printf "%sResolved Build Configuration%s\n" "$$_C_B" "$$_C_0"; \
	printf "  Version         : %s (%s)\n" "$(PROJECT_VERSION)" "$(GIT_REV)"; \
	printf "  Host            : %s (%s)\n" "$(HOST_OS)" "$(HOST_ARCH)"; \
	printf "  Profile         : %s (%s)\n" "$(PROFILE)" "$(TARGET_DIR)"; \
	printf "  Cargo Target    : %s\n" "$(if $(CARGO_TARGET),$(CARGO_TARGET),<host-default>)"; \
	printf "  DICT Input/Out  : %s -> %s\n" "$(DICT_INPUT)" "$(DICT_OUT)"; \
	printf "  PREFIX / DESTDIR: %s / %s\n" "$(PREFIX)" "$(if $(DESTDIR),$(DESTDIR),<none>)"; \
	printf "  XDG User Paths  : %s | %s\n" "$(XDG_BIN_HOME)" "$(XDG_DATA_HOME)"

.PHONY: doctor
doctor: ## Probe compilers, native OS dev headers, cross-targets & IME services
	$(Q)$(color_env); \
	$(call log_step,Inspecting workspace build environment...); \
	check_cmd() { \
		if command -v "$$1" >/dev/null 2>&1; then \
			printf "  %s[ready]%s  %-16s %s\n" "$$_C_G" "$$_C_0" "$$1" "$$($$1 --version 2>/dev/null | head -n1)"; \
		else \
			printf "  %s[miss]%s   %-16s not found\n" "$$_C_Y" "$$_C_0" "$$1"; \
		fi; \
	}; \
	check_cmd "$(CARGO)"; \
	check_cmd "rustc"; \
	check_cmd "$(RUSTFMT)"; \
	check_cmd "$(CC)"; \
	check_cmd "$(CMAKE)"; \
	check_cmd "$(PYTHON)"; \
	if command -v rustup >/dev/null 2>&1; then \
		installed="$$(rustup target list --installed 2>/dev/null || true)"; \
		for t in x86_64-pc-windows-gnu aarch64-apple-darwin x86_64-apple-darwin; do \
			if printf '%s\n' "$$installed" | grep -qx "$$t"; then \
				printf "  %s[target]%s %-24s installed\n" "$$_C_G" "$$_C_0" "$$t"; \
			else \
				printf "  %s[target]%s %-24s missing (rustup target add %s)\n" "$$_C_Y" "$$_C_0" "$$t" "$$t"; \
			fi; \
		done; \
	fi; \
	if [ "$(HOST_OS)" = "Linux" ]; then \
		if $(probe_gui_link); then \
			printf "  %s[gui]%s    XCB/XKB -dev symlinks ready (full bangla-gui link enabled)\n" "$$_C_G" "$$_C_0"; \
		else \
			printf "  %s[gui]%s    Missing libxcb1-dev/libxkbcommon-dev/libxkbcommon-x11-dev (check-only fallback active)\n" "$$_C_Y" "$$_C_0"; \
		fi; \
		if $(probe_fcitx5); then \
			printf "  %s[fcitx5]%s Fcitx5Core CMake package ready\n" "$$_C_G" "$$_C_0"; \
		else \
			printf "  %s[fcitx5]%s Fcitx5Core headers/cmake missing (optional LGPL addon skipped)\n" "$$_C_D" "$$_C_0"; \
		fi; \
	elif [ "$(HOST_OS)" = "Darwin" ]; then \
		check_cmd "swiftc"; \
		check_cmd "codesign"; \
	fi

# ==============================================================================
##@ Core Build & Artifacts
# ==============================================================================

.PHONY: build
build: build-core build-voice build-adapters ## Build workspace artifacts for current host (auto-checks GUI if -dev libs absent)
	$(Q)if $(probe_gui_link); then \
		$(MAKE) build-gui PROFILE=$(PROFILE) V=$(V); \
	elif [ "$(REQUIRE_GUI_LINK)" = "1" ]; then \
		$(call log_warn,Missing Linux GUI -dev libraries and REQUIRE_GUI_LINK=1 set); \
		exit 1; \
	else \
		$(call log_warn,Linux XCB/XKB -dev symlinks absent -> running cargo check -p bangla-gui); \
		$(CARGO) check $(CARGO_VERBOSE_FLAG) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) -p bangla-gui; \
	fi
	$(Q)$(call log_ok,Workspace build ($(PROFILE)) complete)

.PHONY: build-release
build-release: ## Build release-optimized workspace artifacts
	$(Q)$(MAKE) build PROFILE=release V=$(V) CARGO_TARGET="$(CARGO_TARGET)" CARGO_FLAGS="$(CARGO_FLAGS)"

.PHONY: build-core
build-core: ## Build bangla-core, bangla-dict-builder, and bangla-ffi
	$(Q)$(call log_step,Building core crates ($(PROFILE))...)
	$(Q)$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) \
		-p bangla-core -p bangla-dict-builder -p bangla-ffi

.PHONY: build-voice
build-voice: ## Build offline Bengali Voice-to-Text engine & CLI (engine/bangla-voice)
	$(Q)$(call log_step,Building bangla-voice engine & CLI ($(PROFILE))...)
	$(Q)$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) \
		-p bangla-voice

.PHONY: build-ffi
build-ffi: ## Build bangla-ffi C ABI staticlib and cdylib
	$(Q)$(call log_step,Building bangla-ffi C-ABI libraries ($(PROFILE))...)
	$(Q)$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FLAGS) -p bangla-ffi

.PHONY: build-adapters
build-adapters: ## Build Linux IME adapters, GUI support crate & Windows TSF (on Windows)
	$(Q)$(call log_step,Building OS adapters & bangla-gui-support ($(PROFILE))...)
	$(Q)$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) \
		-p bangla-ibus -p bangla-wayland -p bangla-gui-support \
		$(if $(filter Windows,$(HOST_OS)),-p bangla-windows-tsf,)

.PHONY: build-gui
build-gui: ## Build GPUI + wgpu GUI binary (bangla-gui)
	$(Q)if ! $(probe_gui_link); then \
		$(call log_warn,Cannot link bangla-gui binary: missing libxcb1-dev / libxkbcommon-dev / libxkbcommon-x11-dev); \
		printf "  Debian/Ubuntu: sudo apt-get install -y libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev\n"; \
		printf "  Fedora       : sudo dnf install -y libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel\n"; \
		printf "  Arch         : sudo pacman -S --needed libxcb libxkbcommon libxkbcommon-x11\n"; \
		exit 1; \
	fi
	$(Q)$(call log_step,Building bangla-gui ($(PROFILE))...)
	$(Q)$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) -p bangla-gui

.PHONY: dict
dict: $(DICT_OUT) ## Build offline compressed FST dictionary ($(DICT_OUT))

$(DICT_OUT): $(DICT_INPUT) core/bangla-dict-builder/Cargo.toml $(wildcard core/bangla-dict-builder/src/*.rs)
	$(Q)$(call log_step,Compiling FST dictionary $(DICT_INPUT) -> $@...)
	$(Q)mkdir -p "$(dir $@)"
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) $(CARGO_V) -p bangla-dict-builder -- --input "$(DICT_INPUT)" --output "$@"
	$(Q)$(call log_ok,Dictionary built at $@)

.PHONY: dict-update
dict-update: ## Rebuild checked-in data/bn_seed.fst from data/bn_words.tsv
	$(Q)$(call log_step,Refreshing data/bn_seed.fst...)
	$(Q)$(CARGO) run --release $(CARGO_V) -p bangla-dict-builder -- --input "$(DICT_INPUT)" --output data/bn_seed.fst
	$(Q)$(call log_ok,Updated data/bn_seed.fst)

.PHONY: ffi-header-check
ffi-header-check: ## Verify FFI header parity between core and macOS IMK bridge
	$(Q)$(call log_step,Checking FFI header parity...)
	$(Q)diff -u "$(FFI_HEADER_CORE)" "$(FFI_HEADER_MACOS)"
	$(Q)$(call log_ok,C ABI headers match byte-for-byte)

.PHONY: ffi-header-sync
ffi-header-sync: ## Sync bangla_core.h from core/bangla-ffi to platforms/macos-imk
	$(Q)$(call log_step,Syncing $(FFI_HEADER_CORE) -> $(FFI_HEADER_MACOS)...)
	$(Q)cp "$(FFI_HEADER_CORE)" "$(FFI_HEADER_MACOS)"
	$(Q)$(MAKE) ffi-header-check

.PHONY: ffi-smoke
ffi-smoke: ## Build libbangla_ffi.a and run C ABI smoke suite (-Wall -Wextra -Werror)
	$(Q)$(MAKE) build-ffi PROFILE=$(PROFILE) V=$(V)
	$(Q)$(MAKE) "$(SMOKE_BIN)" PROFILE=$(PROFILE) V=$(V)
	$(Q)$(call log_step,Executing C ABI smoke binary $(SMOKE_BIN)...)
	$(Q)"./$(SMOKE_BIN)"

$(SMOKE_BIN): $(SMOKE_SRC) $(FFI_HEADER_CORE) $(FFI_STATIC_LIB)
	$(Q)$(call log_step,Compiling C ABI smoke test -> $@...)
	$(Q)mkdir -p "$(dir $@)"
	$(Q)$(CC) -Wall -Wextra -Werror -Icore/bangla-ffi/include "$(SMOKE_SRC)" "$(FFI_STATIC_LIB)" $(SMOKE_LDFLAGS) -o "$@"

# ==============================================================================
##@ Quality, Testing & Security Audits
# ==============================================================================

.PHONY: test
test: ## Run workspace tests (auto-adapts GUI test linking if Linux -dev libs absent) + FFI smoke
	$(Q)if $(probe_gui_link); then \
		$(call log_step,Running full workspace test suite...); \
		$(CARGO) test $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) --workspace --all-targets; \
	elif [ "$(REQUIRE_GUI_LINK)" = "1" ]; then \
		$(call log_warn,Missing Linux GUI -dev libraries and REQUIRE_GUI_LINK=1 set); \
		exit 1; \
	else \
		$(call log_warn,Linux XCB/XKB -dev symlinks absent -> excluding bangla-gui test binary link); \
		$(CARGO) test $(CARGO_V) $(CARGO_TARGET_FLAG) $(CARGO_FEATURES_FLAG) $(CARGO_FLAGS) --workspace --exclude bangla-gui --all-targets; \
		$(CARGO) check $(CARGO_V) -p bangla-gui; \
	fi
	$(Q)$(MAKE) ffi-smoke PROFILE=$(PROFILE) V=$(V)
	$(Q)$(call log_ok,All executed tests passed)

.PHONY: test-core
test-core: ## Run core engine, FST dict builder & FFI unit/property tests
	$(Q)$(call log_step,Testing core crates...)
	$(Q)$(CARGO) test $(CARGO_V) -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets

.PHONY: test-voice
test-voice: ## Run offline Voice engine unit, DSP, VAD, FST & anti-hallucination tests
	$(Q)$(call log_step,Testing bangla-voice engine...)
	$(Q)$(CARGO) test $(CARGO_V) -p bangla-voice --all-targets

.PHONY: voice-bench
voice-bench: ## Run built-in 99% safe-abstain & zero-hallucination voice benchmark
	$(Q)$(call log_step,Running bangla-voice built-in 99% clean-pass benchmark...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) $(CARGO_V) -p bangla-voice --bin bangla_voice_cli -- eval

.PHONY: test-adapters
test-adapters: ## Run IBus, Wayland, Windows TSF & GUI-support adapter tests
	$(Q)$(call log_step,Testing IME adapters & GUI support...)
	$(Q)$(CARGO) test $(CARGO_V) -p bangla-ibus -p bangla-wayland -p bangla-windows-tsf -p bangla-gui-support --all-targets

.PHONY: test-gui
test-gui: ## Run bangla-gui-support & bangla-gui tests (requires Linux -dev libs)
	$(Q)$(CARGO) test $(CARGO_V) -p bangla-gui-support --all-targets
	$(Q)if $(probe_gui_link); then \
		$(CARGO) test $(CARGO_V) -p bangla-gui --all-targets; \
	else \
		$(call log_warn,Missing Linux XCB/XKB -dev symlinks -> running cargo check -p bangla-gui); \
		$(CARGO) check $(CARGO_V) -p bangla-gui; \
	fi

.PHONY: fmt
fmt: ## Format all Rust source files in workspace
	$(Q)$(call log_step,Formatting workspace Rust sources...)
	$(Q)$(CARGO) fmt --all

.PHONY: fmt-check
fmt-check: ## Check formatting without modifying workspace files
	$(Q)$(call log_step,Checking workspace Rust formatting...)
	$(Q)$(CARGO) fmt --all -- --check

.PHONY: lint
lint: ## Run strict Clippy (-D warnings) across workspace and available cross-targets
	$(Q)$(call log_step,Running Clippy (-D warnings) across workspace...)
	$(Q)$(CARGO) clippy $(CARGO_V) --workspace --all-targets -- -D warnings
	$(Q)if command -v rustup >/dev/null 2>&1; then \
		installed="$$(rustup target list --installed 2>/dev/null || true)"; \
		if printf '%s\n' "$$installed" | grep -qx "x86_64-pc-windows-gnu"; then \
			$(CARGO) clippy $(CARGO_V) -p bangla-windows-tsf --target x86_64-pc-windows-gnu --all-targets -- -D warnings; \
		fi; \
		for mac_t in aarch64-apple-darwin x86_64-apple-darwin; do \
			if printf '%s\n' "$$installed" | grep -qx "$$mac_t"; then \
				$(CARGO) clippy $(CARGO_V) -p bangla-ffi --target "$$mac_t" -- -D warnings; \
			fi; \
		done; \
	fi
	$(Q)$(call log_ok,Clippy clean with zero warnings)

.PHONY: check
check: lint ffi-header-check safety-audit ## Run fast static validation (Clippy, GUI check, FFI parity, safety audit)
	$(Q)$(CARGO) check $(CARGO_V) -p bangla-gui
	$(Q)$(call log_ok,Static checks passed)

define SAFETY_AUDIT_SCRIPT
import pathlib, re

lib_rs = pathlib.Path("core/bangla-core/src/lib.rs").read_text()
assert "#![deny(unsafe_code)]" in lib_rs, "Missing #![deny(unsafe_code)] in bangla-core/src/lib.rs"
voice_lib_rs = pathlib.Path("engine/bangla-voice/src/lib.rs").read_text()
assert "#![deny(unsafe_code)]" in voice_lib_rs, "Missing #![deny(unsafe_code)] in bangla-voice/src/lib.rs"

unsafe_hits = []
for root in ("core/bangla-core/src", "engine/bangla-voice/src"):
    for p in pathlib.Path(root).rglob("*.rs"):
        if p.as_posix() == "core/bangla-core/src/dict/mmap.rs":
            continue
        for i, line in enumerate(p.read_text().splitlines(), 1):
            code = re.sub(r"//.*", "", line)
            if re.search(r"\bunsafe(\s*\{|\s+(fn|impl|trait))", code):
                unsafe_hits.append(f"{p}:{i}")
assert not unsafe_hits, f"Unexpected unsafe outside dict/mmap.rs: {unsafe_hits}"

unbounded = [
    f"{p}:{i}"
    for p in pathlib.Path("core").rglob("*.rs")
    for i, l in enumerate(p.read_text().splitlines(), 1)
    if "Levenshtein::new(" in re.sub(r"//.*", "", l)
]
assert not unbounded, f"Unbounded Levenshtein::new found: {unbounded}"

prod_panics = []
for root in ("core", "engine"):
    for p in pathlib.Path(root).rglob("*.rs"):
        if "/src/" not in p.as_posix():
            continue
        text = p.read_text().split("#[cfg(test)]")[0]
        for i, l in enumerate(text.splitlines(), 1):
            if re.search(r"\.(unwrap|expect)\(", re.sub(r"//.*", "", l)):
                prod_panics.append(f"{p}:{i}")
assert not prod_panics, f"Production unwrap/expect found in core/engine: {prod_panics}"

ffi_text = pathlib.Path("core/bangla-ffi/src/lib.rs").read_text().split("#[cfg(test)]")[0]
fns = re.findall(
    r'pub\s+unsafe\s+extern\s+"C"\s+fn\s+([a-zA-Z0-9_]+)(.*?)(?=\n#\[no_mangle\]|\npub\s+unsafe|\Z)',
    ffi_text,
    re.S,
)
missing_cw = [name for name, body in fns if "catch_unwind" not in body]
assert fns and not missing_cw, f"FFI fns missing catch_unwind: {missing_cw}"

forbidden = re.compile(r"WH_KEYBOARD_LL|CGEventTapCreate|XGrabKey|XRecord|/dev/input/event|IMKCandidates")
hook_hits = []
for root in ("core", "engine", "platforms"):
    for p in pathlib.Path(root).rglob("*"):
        if p.suffix not in {".rs", ".c", ".cpp", ".h", ".m", ".swift"}:
            continue
        for i, l in enumerate(p.read_text(errors="ignore").splitlines(), 1):
            code = re.sub(r"//.*", "", l)
            if forbidden.search(code):
                hook_hits.append(f"{p}:{i}")
assert not hook_hits, f"Forbidden hook/IMKCandidates pattern in source: {hook_hits}"

voice_bin_re = re.compile(r"\bCommand::new\b|\bort::|libonnxruntime|onnxruntime\.dll")
voice_bin_hits = []
for p in pathlib.Path("engine/bangla-voice/src").rglob("*.rs"):
    for i, l in enumerate(p.read_text().splitlines(), 1):
        code = re.sub(r"//.*", "", l)
        if voice_bin_re.search(code):
            voice_bin_hits.append(f"{p}:{i}")
assert not voice_bin_hits, f"Forbidden external binary/ORT usage in bangla-voice: {voice_bin_hits}"

print("Safety invariants verified: deny(unsafe), bounded Levenshtein, catch_unwind, zero panics/hooks/external-binaries.")
endef
export SAFETY_AUDIT_SCRIPT

.PHONY: safety-audit
safety-audit: ## Verify AGENTS.md & core-invariants (deny(unsafe), bounded FST, catch_unwind, zero hooks)
	$(Q)$(call log_step,Auditing core safety & zero-hook invariants...)
	$(Q)$(PYTHON) -c "$$SAFETY_AUDIT_SCRIPT"

.PHONY: license-audit
license-audit: ## Run dependency license hygiene audit across all crates
	$(Q)$(call log_step,Running license hygiene audit (scripts/audit_licenses.py)...)
	$(Q)$(CARGO) metadata --format-version=1 | $(PYTHON) scripts/audit_licenses.py

.PHONY: ci
ci: check test voice-bench dict ffi-header-check cross-check license-audit ## Full local CI pipeline matching .github/workflows/ci.yml
	$(Q)if [ "$(HOST_OS)" = "Linux" ]; then \
		$(MAKE) ensure-fcitx5-sysroot V=$(V); \
		if $(probe_fcitx5); then \
			$(MAKE) build-fcitx5 V=$(V); \
		fi; \
	elif [ "$(HOST_OS)" = "Darwin" ]; then \
		$(MAKE) build-macos V=$(V); \
	elif [ "$(HOST_OS)" = "Windows" ]; then \
		$(MAKE) build-windows V=$(V); \
	fi
	$(Q)$(call log_ok,Full CI verification suite passed!)

# ==============================================================================
##@ Cross-Compilation & Native Platforms
# ==============================================================================

.PHONY: cross-check
cross-check: ## Cross-check Windows TSF GNU target & macOS FFI Universal targets
	$(Q)$(call log_step,Cross-checking Windows & macOS targets...)
	$(Q)if ! command -v rustup >/dev/null 2>&1; then \
		$(call log_warn,rustup not available -> skipping cross-target check); \
	else \
		installed="$$(rustup target list --installed 2>/dev/null || true)"; \
		for spec in "bangla-windows-tsf:x86_64-pc-windows-gnu" "bangla-ffi:aarch64-apple-darwin" "bangla-ffi:x86_64-apple-darwin"; do \
			pkg="$${spec%%:*}"; tgt="$${spec#*:}"; \
			if printf '%s\n' "$$installed" | grep -qx "$$tgt"; then \
				$(CARGO) check $(CARGO_V) -p "$$pkg" --target "$$tgt"; \
			else \
				$(call log_warn,Skipping $$pkg ($$tgt not installed — run: rustup target add $$tgt)); \
			fi; \
		done; \
	fi

.PHONY: ensure-fcitx5-sysroot
ensure-fcitx5-sysroot: ## Auto-populate $(FCITX5_SYSROOT) via non-root apt-get download when distro dev headers/cmake are absent
	$(Q)if [ "$(HOST_OS)" = "Linux" ] && ! $(probe_fcitx5); then \
		if command -v apt-get >/dev/null 2>&1 && command -v dpkg-deb >/dev/null 2>&1; then \
			$(call log_step,Fetching Fcitx5Core C++ headers into $(FCITX5_SYSROOT) (zero sudo)...); \
			rm -rf "$(FCITX5_DEB_CACHE)"; \
			mkdir -p "$(FCITX5_DEB_CACHE)" "$(FCITX5_SYSROOT)"; \
			(cd "$(FCITX5_DEB_CACHE)" && apt-get download libfcitx5core-dev libfcitx5utils-dev libfcitx5config-dev >/dev/null); \
			for deb in "$(FCITX5_DEB_CACHE)"/*.deb; do \
				dpkg-deb -x "$$deb" "$(FCITX5_SYSROOT)"; \
			done; \
			$(call log_ok,Populated $(FCITX5_SYSROOT)); \
		fi; \
	fi

.PHONY: build-fcitx5
build-fcitx5: ensure-fcitx5-sysroot ## Build isolated LGPL-2.1 C++20 Fcitx5 addon (via CMake or g++ against distro Fcitx5 headers)
	$(Q)if ! $(probe_fcitx5); then \
		$(call log_warn,Fcitx5Core headers/cmake missing -> install libfcitx5core-dev or populate $(FCITX5_SYSROOT)); \
		exit 1; \
	fi
	$(Q)$(call log_step,Building release libbangla_ffi.a + Shadhin Fcitx5 C++20 addon...)
	$(Q)$(CARGO) build --release $(CARGO_V) -p bangla-ffi
	$(Q)if command -v $(CMAKE) >/dev/null 2>&1 && ( \
			$(PKG_CONFIG) --exists Fcitx5Core 2>/dev/null || \
			[ -d /usr/lib/x86_64-linux-gnu/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/aarch64-linux-gnu/cmake/Fcitx5Core ] ); then \
		$(CMAKE) -S platforms/linux-fcitx5 -B "$(FCITX5_BUILD_DIR)"; \
		$(CMAKE) --build "$(FCITX5_BUILD_DIR)" --parallel; \
	else \
		inc_root="$(FCITX5_SYSROOT)/usr/include/Fcitx5"; \
		if [ -d /usr/include/Fcitx5/Core ]; then inc_root="/usr/include/Fcitx5"; fi; \
		multiarch="x86_64-linux-gnu"; \
		if [ "$(HOST_ARCH)" = "aarch64" ] || [ "$(HOST_ARCH)" = "arm64" ]; then multiarch="aarch64-linux-gnu"; fi; \
		core_so=""; \
		for f in /usr/lib/$$multiarch/libFcitx5Core.so.* /usr/lib/libFcitx5Core.so.*; do \
			if [ -e "$$f" ]; then core_so="$$f"; break; fi; \
		done; \
		utils_so=""; \
		for f in /usr/lib/$$multiarch/libFcitx5Utils.so.* /usr/lib/libFcitx5Utils.so.*; do \
			if [ -e "$$f" ]; then utils_so="$$f"; break; fi; \
		done; \
		if [ -z "$$core_so" ] || [ -z "$$utils_so" ]; then \
			$(call log_warn,Missing runtime libFcitx5Core.so / libFcitx5Utils.so); \
			exit 1; \
		fi; \
		mkdir -p "$(FCITX5_BUILD_DIR)"; \
		sed "s|@PROJECT_VERSION@|$(PROJECT_VERSION)|g" platforms/linux-fcitx5/data/shadhin-addon.conf.in > "$(FCITX5_BUILD_DIR)/shadhin-addon.conf"; \
		g++ -std=c++20 -O2 -Wall -Wextra -Werror -fPIC -shared \
			-Icore/bangla-ffi/include \
			-I"$$inc_root/Core" -I"$$inc_root/Utils" -I"$$inc_root/Config" \
			platforms/linux-fcitx5/src/bangla_fcitx5.cpp \
			target/release/libbangla_ffi.a "$$core_so" "$$utils_so" \
			-lpthread -ldl -lm -o "$(FCITX5_BUILD_DIR)/libshadhin.so"; \
	fi
	$(Q)$(call log_ok,Fcitx5 addon built in $(FCITX5_BUILD_DIR))

.PHONY: build-windows
build-windows: ## Build or cross-check Windows TSF COM DLL (x86_64-pc-windows-msvc|gnu)
	$(Q)if [ "$(HOST_OS)" = "Windows" ]; then \
		$(call log_step,Building Windows TSF COM DLL (x86_64-pc-windows-msvc, $(PROFILE))...); \
		$(CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_V) -p bangla-windows-tsf --target x86_64-pc-windows-msvc; \
	else \
		$(call log_step,Cross-checking Windows TSF COM DLL from $(HOST_OS) (x86_64-pc-windows-gnu)...); \
		$(CARGO) check $(CARGO_V) -p bangla-windows-tsf --target x86_64-pc-windows-gnu; \
	fi

.PHONY: build-macos
build-macos: ## Build signed Universal Binary Shadhin.app bundle (macOS host only)
	$(Q)if [ "$(HOST_OS)" != "Darwin" ]; then \
		$(call log_warn,macOS .app bundle requires macOS Xcode/swiftc; cross-checking bangla-ffi targets instead); \
		$(CARGO) check $(CARGO_V) -p bangla-ffi --target aarch64-apple-darwin; \
		$(CARGO) check $(CARGO_V) -p bangla-ffi --target x86_64-apple-darwin; \
	else \
		$(call log_step,Building Universal Binary Shadhin.app...); \
		chmod +x platforms/macos-imk/scripts/build-macos-universal.sh; \
		./platforms/macos-imk/scripts/build-macos-universal.sh; \
		plutil -lint target/Shadhin.app/Contents/Info.plist; \
		codesign --verify --deep --strict target/Shadhin.app; \
	fi

# ==============================================================================
##@ Run & Live Development
# ==============================================================================

.PHONY: run-gui
run-gui: build-gui ## Build and launch Shadhin Settings, Tray, Top Bar & Layout Viewer
	$(Q)$(call log_step,Launching shadhin GUI...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) -p bangla-gui --bin shadhin

.PHONY: run-ibus
run-ibus: ## Run bangla-ibus D-Bus engine daemon in foreground
	$(Q)$(call log_step,Launching bangla-ibus...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) -p bangla-ibus

.PHONY: run-wayland
run-wayland: ## Run bangla-wayland input-method-v2 client in foreground
	$(Q)$(call log_step,Launching bangla-wayland...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) -p bangla-wayland

.PHONY: run-voice-listen
run-voice-listen: ## Start live offline Bengali Voice Dictation loop (+ IME IPC)
	$(Q)$(call log_step,Starting Bangla Voice Live Dictation (press F7/Ctrl+Alt+V to toggle, Ctrl+C to quit)...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) -p bangla-voice --bin bangla_voice_cli -- listen

.PHONY: setup-voice
setup-voice: ## Download Silero VAD v5 & Bengali Zipformer (~86 MB) via pure-Rust TLS
	$(Q)$(call log_step,Setting up offline Bengali Voice models (0 external binaries)...)
	$(Q)$(CARGO) run $(CARGO_PROFILE_FLAG) -p bangla-voice --bin bangla_voice_cli -- setup

.PHONY: watch
watch: ## Watch files and re-run `make check` automatically (requires cargo-watch)
	$(Q)if ! command -v cargo-watch >/dev/null 2>&1; then \
		$(call log_warn,cargo-watch not installed (install with: cargo install cargo-watch)); \
		exit 1; \
	fi
	$(Q)cargo watch -s "$(MAKE) check"

# ==============================================================================
##@ Install, Package & Clean
# ==============================================================================

.PHONY: install-user
install-user: build dict ## Install binaries, IBus component XML & desktop entry into ~/.local (no root)
	$(Q)if [ "$(HOST_OS)" != "Linux" ]; then \
		$(call log_warn,install-user targets XDG/IBus Linux user paths; see platforms/ for macOS/Windows installers); \
		exit 1; \
	fi
	$(Q)$(call log_step,Installing user artifacts into $(XDG_BIN_HOME) & $(XDG_DATA_HOME)...)
	$(Q)$(INSTALL) -d \
		"$(XDG_BIN_HOME)" \
		"$(XDG_DATA_HOME)/ibus/component" \
		"$(XDG_DATA_HOME)/applications" \
		"$(XDG_DATA_HOME)/shadhin" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/apps" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/status"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-ibus" "$(XDG_BIN_HOME)/bangla-ibus"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-wayland" "$(XDG_BIN_HOME)/bangla-wayland"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla_voice_cli" "$(XDG_BIN_HOME)/bangla-voice-cli"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/status/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
	$(Q)$(INSTALL) -m 644 "$(DICT_OUT)" "$(XDG_DATA_HOME)/shadhin/bn_seed.fst"
	$(Q)sed "s|/usr/lib/shadhin/bangla-ibus|$(XDG_BIN_HOME)/bangla-ibus|g" \
		platforms/linux-ibus/data/shadhin.xml > "$(XDG_DATA_HOME)/ibus/component/shadhin.xml"
	$(Q)rm -f "$(XDG_DATA_HOME)/ibus/component/bangla.xml" "$(XDG_DATA_HOME)/applications/bangla-ime.desktop"
	$(Q)if [ -x "$(TARGET_DIR)/shadhin" ]; then \
		$(INSTALL) -m 755 "$(TARGET_DIR)/shadhin" "$(XDG_BIN_HOME)/shadhin"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=%s/shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;Settings;\nStartupWMClass=shadhin\n' \
			"$(XDG_BIN_HOME)" > "$(XDG_DATA_HOME)/applications/shadhin.desktop"; \
		chmod 644 "$(XDG_DATA_HOME)/applications/shadhin.desktop"; \
	else \
		$(call log_warn,Skipping shadhin binary & launcher entry (not built)); \
	fi
	$(Q)$(call log_ok,User installation complete (run `ibus restart` on GNOME/X11 if using IBus))

.PHONY: uninstall-user
uninstall-user: ## Remove ~/.local binaries, IBus XML, FST dict & desktop entry
	$(Q)$(call log_step,Removing user installation from $(XDG_BIN_HOME) & $(XDG_DATA_HOME)...)
	$(Q)rm -f \
		"$(XDG_BIN_HOME)/bangla-ibus" \
		"$(XDG_BIN_HOME)/bangla-wayland" \
		"$(XDG_BIN_HOME)/bangla-voice-cli" \
		"$(XDG_BIN_HOME)/bangla-gui" \
		"$(XDG_BIN_HOME)/shadhin" \
		"$(XDG_DATA_HOME)/ibus/component/bangla.xml" \
		"$(XDG_DATA_HOME)/ibus/component/shadhin.xml" \
		"$(XDG_DATA_HOME)/applications/bangla-ime.desktop" \
		"$(XDG_DATA_HOME)/applications/shadhin.desktop" \
		"$(XDG_DATA_HOME)/applications/bangla-voice-dictation.desktop" \
		"$(XDG_DATA_HOME)/applications/shadhin-voice-dictation.desktop" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/bangla-ime.svg" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/shadhin.svg" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/status/shadhin.svg" \
		"$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/fcitx-shadhin.svg" \
		"$(XDG_DATA_HOME)/bangla-ime/bn_seed.fst" \
		"$(XDG_DATA_HOME)/shadhin/bn_seed.fst"
	$(Q)rmdir "$(XDG_DATA_HOME)/bangla-ime" "$(XDG_DATA_HOME)/shadhin" 2>/dev/null || true
	$(Q)$(call log_ok,User uninstall complete)

.PHONY: install
install: build dict ## Install/stage binaries, C FFI lib/header & IBus XML (supports DESTDIR & PREFIX)
	$(Q)$(call log_step,Installing into $(DESTDIR)$(PREFIX) ($(PROFILE))...)
	$(Q)$(INSTALL) -d \
		"$(DESTDIR)$(BINDIR)" \
		"$(DESTDIR)$(LIBDIR)/shadhin" \
		"$(DESTDIR)$(INCLUDEDIR)" \
		"$(DESTDIR)$(DATADIR)/shadhin" \
		"$(DESTDIR)$(DATADIR)/ibus/component" \
		"$(DESTDIR)$(DATADIR)/applications" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status" \
		"$(DESTDIR)$(DATADIR)/pixmaps"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-ibus$(EXE_EXT)" "$(DESTDIR)$(LIBDIR)/shadhin/bangla-ibus$(EXE_EXT)"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-wayland$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/bangla-wayland$(EXE_EXT)"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla_voice_cli$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/bangla-voice-cli$(EXE_EXT)"
	$(Q)if [ -f "$(FFI_STATIC_LIB)" ]; then $(INSTALL) -m 644 "$(FFI_STATIC_LIB)" "$(DESTDIR)$(LIBDIR)/libbangla_ffi.a"; fi
	$(Q)if [ -f "$(FFI_SHARED_LIB)" ]; then $(INSTALL) -m 755 "$(FFI_SHARED_LIB)" "$(DESTDIR)$(LIBDIR)/libbangla_ffi.$(SHLIB_EXT)"; fi
	$(Q)$(INSTALL) -m 644 "$(FFI_HEADER_CORE)" "$(DESTDIR)$(INCLUDEDIR)/bangla_core.h"
	$(Q)$(INSTALL) -m 644 "$(DICT_OUT)" "$(DESTDIR)$(DATADIR)/shadhin/bn_seed.fst"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/pixmaps/shadhin.svg"
	$(Q)sed "s|/usr/lib/shadhin/bangla-ibus|$(LIBDIR)/shadhin/bangla-ibus|g" \
		platforms/linux-ibus/data/shadhin.xml > "$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml"
	$(Q)chmod 644 "$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml"
	$(Q)if [ -x "$(TARGET_DIR)/shadhin$(EXE_EXT)" ]; then \
		$(INSTALL) -m 755 "$(TARGET_DIR)/shadhin$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/shadhin$(EXE_EXT)"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=%s/shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;Settings;\nStartupWMClass=shadhin\n' \
			"$(BINDIR)" > "$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"; \
		chmod 644 "$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"; \
	fi
	$(Q)if [ -d "$(FCITX5_BUILD_DIR)" ]; then \
		if [ -f "$(FCITX5_BUILD_DIR)/cmake_install.cmake" ]; then \
			DESTDIR="$(DESTDIR)" $(CMAKE) --install "$(FCITX5_BUILD_DIR)" --prefix "$(PREFIX)"; \
		elif [ -f "$(FCITX5_BUILD_DIR)/libshadhin.so" ]; then \
			multiarch=$$(dpkg-architecture -qDEB_HOST_MULTIARCH 2>/dev/null || case "$(HOST_ARCH)" in aarch64|arm64) echo aarch64-linux-gnu ;; *) echo x86_64-linux-gnu ;; esac); \
			fcitx_addon_dir="$(PREFIX)/lib/$$multiarch/fcitx5"; \
			if [ ! -d "/usr/lib/$$multiarch/fcitx5" ] && [ -d /usr/lib/fcitx5 ]; then fcitx_addon_dir="$(LIBDIR)/fcitx5"; fi; \
			$(INSTALL) -d "$(DESTDIR)$$fcitx_addon_dir" "$(DESTDIR)$(DATADIR)/fcitx5/addon" "$(DESTDIR)$(DATADIR)/fcitx5/inputmethod"; \
			$(INSTALL) -m 755 "$(FCITX5_BUILD_DIR)/libshadhin.so" "$(DESTDIR)$$fcitx_addon_dir/libshadhin.so"; \
			$(INSTALL) -m 644 "$(FCITX5_BUILD_DIR)/shadhin-addon.conf" "$(DESTDIR)$(DATADIR)/fcitx5/addon/shadhin.conf"; \
			$(INSTALL) -m 644 platforms/linux-fcitx5/data/shadhin.conf "$(DESTDIR)$(DATADIR)/fcitx5/inputmethod/shadhin.conf"; \
		fi; \
	fi
	$(Q)$(call log_ok,Installation staged under $(DESTDIR)$(PREFIX))

.PHONY: uninstall
uninstall: ## Remove installed artifacts under $(DESTDIR)$(PREFIX)
	$(Q)$(call log_step,Removing files under $(DESTDIR)$(PREFIX)...)
	$(Q)rm -f \
		"$(DESTDIR)$(LIBDIR)/shadhin/bangla-ibus$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/bangla-wayland$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/bangla-voice-cli$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/shadhin$(EXE_EXT)" \
		"$(DESTDIR)$(LIBDIR)/libbangla_ffi.a" \
		"$(DESTDIR)$(LIBDIR)/libbangla_ffi.$(SHLIB_EXT)" \
		"$(DESTDIR)$(INCLUDEDIR)/bangla_core.h" \
		"$(DESTDIR)$(DATADIR)/shadhin/bn_seed.fst" \
		"$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/fcitx-shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/pixmaps/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"
	$(Q)rmdir "$(DESTDIR)$(LIBDIR)/shadhin" "$(DESTDIR)$(DATADIR)/shadhin" 2>/dev/null || true
	$(Q)$(call log_ok,Uninstall complete)

.PHONY: dist
dist: build dict ffi-header-check ## Stage release bundle tarball & SHA-256 checksum under $(DIST_DIR)
	$(Q)pkg_name="shadhin-$(PROJECT_VERSION)-$(HOST_OS)-$(HOST_ARCH)"; \
	stage="$(DIST_DIR)/$$pkg_name"; \
	tarball="$(DIST_DIR)/$$pkg_name.tar.gz"; \
	$(call log_step,Staging distribution archive -> $$tarball...); \
	rm -rf "$$stage"; \
	mkdir -p "$$stage/bin" "$$stage/lib" "$$stage/include" "$$stage/share/shadhin" "$$stage/share/ibus/component"; \
	cp "$(TARGET_DIR)/bangla-ibus$(EXE_EXT)" "$$stage/bin/"; \
	cp "$(TARGET_DIR)/bangla-wayland$(EXE_EXT)" "$$stage/bin/"; \
	cp "$(TARGET_DIR)/bangla_voice_cli$(EXE_EXT)" "$$stage/bin/"; \
	if [ -x "$(TARGET_DIR)/shadhin$(EXE_EXT)" ]; then cp "$(TARGET_DIR)/shadhin$(EXE_EXT)" "$$stage/bin/"; fi; \
	cp "$(FFI_STATIC_LIB)" "$$stage/lib/"; \
	if [ -f "$(FFI_SHARED_LIB)" ]; then cp "$(FFI_SHARED_LIB)" "$$stage/lib/"; fi; \
	cp "$(FFI_HEADER_CORE)" "$$stage/include/"; \
	cp "$(DICT_OUT)" "$$stage/share/shadhin/bn_seed.fst"; \
	cp platforms/linux-ibus/data/shadhin.xml "$$stage/share/ibus/component/"; \
	cp README.md THIRD_PARTY_NOTICES.md "$$stage/"; \
	tar -C "$(DIST_DIR)" -czf "$$tarball" "$$pkg_name"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "$$pkg_name.tar.gz" > "$$pkg_name.tar.gz.sha256"); \
	elif command -v shasum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && shasum -a 256 "$$pkg_name.tar.gz" > "$$pkg_name.tar.gz.sha256"); \
	fi; \
	rm -rf "$$stage"; \
	$(call log_ok,Created $$tarball)

.PHONY: deb
deb: build dict ffi-header-check ## Build zero-setup Debian/Ubuntu .deb package under $(DIST_DIR)
	$(Q)if ! command -v dpkg-deb >/dev/null 2>&1; then \
		$(call log_warn,dpkg-deb not installed (Debian/Ubuntu packaging requires dpkg)); \
		exit 1; \
	fi
	$(Q)if [ "$(HOST_OS)" = "Linux" ] && [ "$(ALLOW_NO_FCITX5)" != "1" ]; then \
		$(MAKE) build-fcitx5 V=$(V); \
	elif [ "$(HOST_OS)" = "Linux" ] && $(probe_fcitx5); then \
		$(MAKE) build-fcitx5 V=$(V); \
	fi
	$(Q)deb_arch=$$(dpkg --print-architecture 2>/dev/null || case "$(HOST_ARCH)" in x86_64) echo amd64 ;; aarch64|arm64) echo arm64 ;; *) echo amd64 ;; esac); \
	pkg_ver="$(PROJECT_VERSION)"; \
	stage="$(DIST_DIR)/deb-stage-$$deb_arch"; \
	deb_out="$(DIST_DIR)/shadhin_$${pkg_ver}_$${deb_arch}.deb"; \
	$(call log_step,Building Debian package -> $$deb_out...); \
	rm -rf "$$stage"; \
	mkdir -p "$$stage/DEBIAN" "$$stage/etc/xdg/autostart" "$(DIST_DIR)"; \
	$(MAKE) install DESTDIR="$$stage" PREFIX=/usr PROFILE=$(PROFILE) V=$(V); \
	if [ "$(ALLOW_NO_FCITX5)" != "1" ]; then \
		if [ ! -f "$$stage/usr/share/fcitx5/addon/shadhin.conf" ] || [ ! -f "$$stage/usr/share/fcitx5/inputmethod/shadhin.conf" ] || [ -z "$$(find "$$stage/usr/lib" -name libshadhin.so 2>/dev/null)" ]; then \
			$(call log_warn,Fcitx5 addon artifacts missing in deb staging! Pass ALLOW_NO_FCITX5=1 only for non-Fcitx5 builds.); \
			exit 1; \
		fi; \
	fi; \
	if [ ! -x "$$stage/usr/bin/shadhin" ]; then \
		$(call log_warn,Shadhin GUI binary missing in deb staging!); \
		exit 1; \
	fi; \
	$(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$$stage/usr/bin/shadhin-enable-input"; \
	printf '[Desktop Entry]\nType=Application\nName=Shadhin Input Setup\nComment=Enables Shadhin input source for zero-setup F12 typing\nExec=/usr/bin/shadhin-enable-input --no-gui\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n' \
		> "$$stage/etc/xdg/autostart/shadhin-setup.desktop"; \
	chmod 644 "$$stage/etc/xdg/autostart/shadhin-setup.desktop"; \
	printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=/usr/bin/shadhin --tray\nIcon=shadhin\nTerminal=false\nCategories=Utility;Settings;\nStartupWMClass=shadhin\nX-GNOME-Autostart-enabled=true\n' \
		> "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	chmod 644 "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	printf 'Package: shadhin\nVersion: %s\nSection: utils\nPriority: optional\nArchitecture: %s\nMaintainer: Shadhin Contributors <dev@shadhin.local>\nReplaces: bangla-ime\nBreaks: bangla-ime\nProvides: bangla-ime\nDepends: libxcb1, libxkbcommon0, libxkbcommon-x11-0\nRecommends: fcitx5 | ibus\nDescription: Shadhin offline-first Bengali IME and Voice engine\n Press F12 in any application to toggle English pass-through and বাংলা.\n Supports Phonetic, Probhat, Jatiya, Smart Word-Guess Cache, and Voice.\n' \
		"$$pkg_ver" "$$deb_arch" > "$$stage/DEBIAN/control"; \
	printf '#!/bin/sh\nset -e\nif command -v update-desktop-database >/dev/null 2>&1; then\n  update-desktop-database -q /usr/share/applications || true\nfi\nif command -v gtk-update-icon-cache >/dev/null 2>&1; then\n  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\nfi\nrm -f /usr/lib/*/fcitx5/libbangla.so /usr/lib/fcitx5/libbangla.so \\\n  /usr/share/fcitx5/addon/bangla.conf /usr/share/fcitx5/inputmethod/bangla.conf \\\n  /usr/share/ibus/component/bangla.xml /etc/xdg/autostart/bangla-ime.desktop \\\n  /etc/xdg/autostart/bangla-ime-setup.desktop 2>/dev/null || true\nfor bus in /run/user/*/bus; do\n  [ -S "$$bus" ] || continue\n  uid=$$(basename "$$(dirname "$$bus")")\n  case "$$uid" in ""|*[!0-9]*) continue ;; esac\n  [ "$$uid" -ge 1000 ] || continue\n  usr=$$(id -nu "$$uid" 2>/dev/null || true)\n  [ -n "$$usr" ] && [ "$$usr" != "root" ] || continue\n  homedir=$$(getent passwd "$$usr" 2>/dev/null | cut -d: -f6 || true)\n  [ -n "$$homedir" ] || continue\n  disp="$${DISPLAY:-}"\n  if [ -z "$$disp" ]; then\n    for xs in /tmp/.X11-unix/X*; do\n      [ -S "$$xs" ] || continue\n      xnum="$${xs##*/X}"\n      case "$$xnum" in *[!0-9]*|"") continue ;; esac\n      disp=":$$xnum"\n      break\n    done\n  fi\n  disp="$${disp:-:0}"\n  pkill -u "$$usr" -x bangla-gui >/dev/null 2>&1 || true\n  pkill -u "$$usr" -x shadhin >/dev/null 2>&1 || true\n  su -s /bin/sh "$$usr" -c '\''HOME="$$1" XDG_RUNTIME_DIR="/run/user/$$2" DBUS_SESSION_BUS_ADDRESS="unix:path=$$3" DISPLAY="$$4" /usr/bin/shadhin-enable-input --force --no-gui && if command -v systemd-run >/dev/null 2>&1; then systemd-run --user --collect --quiet /usr/bin/shadhin --tray >/dev/null 2>&1 || nohup /usr/bin/shadhin --tray </dev/null >/dev/null 2>&1 & else nohup /usr/bin/shadhin --tray </dev/null >/dev/null 2>&1 & fi'\'' sh "$$homedir" "$$uid" "$$bus" "$$disp" </dev/null >/dev/null 2>&1 || true\ndone\nexit 0\n' \
		> "$$stage/DEBIAN/postinst"; \
	chmod 755 "$$stage/DEBIAN/postinst"; \
	dpkg-deb --build --root-owner-group "$$stage" "$$deb_out"; \
	rm -rf "$$stage"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "shadhin_$${pkg_ver}_$${deb_arch}.deb" > "shadhin_$${pkg_ver}_$${deb_arch}.deb.sha256"); \
	fi; \
	$(call log_ok,Created $$deb_out)

.PHONY: clean-local
clean-local: ## Clean staged binaries/dicts/dist/CMake builds while keeping Cargo cache
	$(Q)$(call log_step,Cleaning staged artifacts inside target/...)
	$(Q)rm -rf "$(SMOKE_BIN)" "$(DICT_OUT)" "$(FCITX5_BUILD_DIR)" "$(DIST_DIR)" \
		target/macos-imk-build target/universal-apple-darwin target/BanglaIME.app target/Shadhin.app \
		target/macos-pkg-stage target/macos-pkg-scripts

.PHONY: clean
clean: clean-local ## Full clean (Cargo target directory + staged artifacts)
	$(Q)$(call log_step,Running cargo clean...)
	$(Q)$(CARGO) clean
