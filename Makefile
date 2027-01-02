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
CARGO ?= cargo
PYTHON ?= python3
PROJECT_VERSION := $(shell CARGO="$(CARGO)" $(PYTHON) scripts/project_version.py)
ifeq ($(strip $(PROJECT_VERSION)),)
$(error Failed to resolve the workspace version; ensure Cargo and Python are available)
endif
GIT_REV := $(shell git rev-parse --short HEAD 2>/dev/null || echo dev)

# ------------------------------------------------------------------------------
# Configuration Knobs (Overridable via `VAR=value`)
# ------------------------------------------------------------------------------
RELEASE ?= 0
ifeq ($(origin PROFILE), undefined)
ifneq ($(filter build-release install install-user dist deb rpm appdir appimage arch-pkg packages build-fcitx5 exe,$(MAKECMDGOALS)),)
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

RUSTFMT ?= rustfmt
CC ?= cc
CMAKE ?= cmake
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
RPMBUILD ?= rpmbuild
APPIMAGETOOL ?= appimagetool
APPIMAGE_RUNTIME ?=
ISCC ?=
WIN_TARGET ?= x86_64-pc-windows-msvc
WIN_ISS := platforms/windows-tsf/installer/Shadhin.iss
WIN_SETUP_EXE := $(DIST_DIR)/shadhin-windows-x64-setup.exe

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
	($(PYTHON) -c 'import os, pathlib; dirs=[pathlib.Path(p) for v in ("LIBRARY_PATH","LD_LIBRARY_PATH") for p in os.environ.get(v,"").split(":") if p] + [pathlib.Path(p) for p in ["/usr/lib/x86_64-linux-gnu","/lib/x86_64-linux-gnu","/usr/lib/aarch64-linux-gnu","/lib/aarch64-linux-gnu","/usr/lib/x86_64-linux-musl","/usr/lib/aarch64-linux-musl","/usr/lib64","/lib64","/usr/lib","/lib","/usr/local/lib64","/usr/local/lib","/run/current-system/sw/lib"]]; has=lambda *ns: any((d/n).exists() for d in dirs for n in ns); raise SystemExit(0 if (has("libxcb.so.1","libxcb.so") and has("libxkbcommon.so.0","libxkbcommon.so") and has("libxkbcommon-x11.so.0","libxkbcommon-x11.so")) else 1)'); \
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
			[ -d /usr/lib64/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/cmake/Fcitx5Core ] || \
			[ -d /usr/local/lib64/cmake/Fcitx5Core ] || \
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
		distro_id="unknown"; \
		if [ -r /etc/os-release ]; then \
			distro_id="$$(awk -F= '/^ID=/{gsub(/"/,"",$$2); print $$2; exit}' /etc/os-release)"; \
		fi; \
		printf "  %s[distro]%s %s\n" "$$_C_C" "$$_C_0" "$$distro_id"; \
		if $(probe_gui_link); then \
			printf "  %s[gui]%s    XCB/XKB shared libs ready (full bangla-gui link enabled)\n" "$$_C_G" "$$_C_0"; \
		else \
			printf "  %s[gui]%s    Missing libxcb / libxkbcommon / libxkbcommon-x11 (check-only fallback active)\n" "$$_C_Y" "$$_C_0"; \
		fi; \
		if $(probe_fcitx5); then \
			printf "  %s[fcitx5]%s Fcitx5Core C++ headers/CMake ready\n" "$$_C_G" "$$_C_0"; \
		else \
			printf "  %s[fcitx5]%s Fcitx5Core headers/cmake missing (optional LGPL addon skipped)\n" "$$_C_D" "$$_C_0"; \
		fi; \
		for pkg_tool in dpkg-deb rpmbuild appimagetool mksquashfs makepkg desktop-file-validate; do \
			if command -v "$$pkg_tool" >/dev/null 2>&1; then \
				printf "  %s[pkg]%s    %-22s available\n" "$$_C_G" "$$_C_0" "$$pkg_tool"; \
			else \
				printf "  %s[pkg]%s    %-22s missing\n" "$$_C_D" "$$_C_0" "$$pkg_tool"; \
			fi; \
		done; \
		printf "  %s[deps]%s   Install build/runtime libs for your distro:\n" "$$_C_C" "$$_C_0"; \
		printf "           Debian/Ubuntu/Mint/Deepin: sudo apt-get install -y build-essential cmake pkg-config libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfcitx5core-dev libfcitx5utils-dev libfcitx5config-dev\n"; \
		printf "           Fedora/RHEL/Rocky/Alma   : sudo dnf install -y gcc-c++ cmake pkgconf-pkg-config libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel fcitx5-devel rpm-build\n"; \
		printf "           openSUSE Leap/Tumbleweed : sudo zypper install -y gcc-c++ cmake pkg-config libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel fcitx5-devel rpm-build\n"; \
		printf "           Arch/Manjaro/EndeavourOS : sudo pacman -S --needed base-devel cmake pkgconf libxcb libxkbcommon libxkbcommon-x11 fcitx5\n"; \
		printf "           Void Linux               : sudo xbps-install -S base-devel cmake pkg-config libxcb-devel libxkbcommon-devel fcitx5-devel\n"; \
		printf "           Alpine Linux (edge/comm) : sudo apk add build-base cmake pkgconf libxcb-dev libxkbcommon-dev fcitx5-dev\n"; \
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

.PHONY: hooks
hooks: ## Install local .githooks (pre-commit + pre-push) via git core.hooksPath
	$(Q)chmod +x .githooks/pre-commit .githooks/pre-push
	$(Q)git config core.hooksPath .githooks
	$(Q)$(call log_ok,Configured git core.hooksPath -> .githooks)

.PHONY: doc-strict
doc-strict: ## Build workspace Rust documentation treating all doc warnings as errors
	$(Q)$(call log_step,Building Rust documentation cleanly (-D warnings)...)
	$(Q)RUSTDOCFLAGS="-D warnings" $(CARGO) doc --no-deps --workspace

.PHONY: audit
audit: ## Run Cargo vulnerability/advisory/supply-chain security checks
	$(Q)if command -v cargo-audit >/dev/null 2>&1; then \
		$(call log_step,Running cargo-audit advisory scan...); \
		cargo audit --deny warnings; \
	else \
		$(call log_warn,cargo-audit not installed -> skipping CVE scan); \
	fi
	$(Q)if command -v cargo-deny >/dev/null 2>&1; then \
		$(call log_step,Running cargo-deny advisories/bans/sources check...); \
		cargo deny check advisories bans sources; \
	fi

.PHONY: test-full
test-full: ## Run full multi-gate visual test dashboard (test_runner.sh / test_runner.ps1)
	$(Q)if [ "$(HOST_OS)" = "Windows" ]; then \
		pwsh -NoProfile -ExecutionPolicy Bypass -File scripts/test_runner.ps1; \
	else \
		bash scripts/test_runner.sh; \
	fi

.PHONY: bench
bench: ## Compile/smoke-check Criterion benchmarks and run empirical RSS/IPC benchmark harness
	$(Q)$(call log_step,Smoke-checking Criterion benchmark targets...)
	$(Q)$(CARGO) bench -p bangla-core -p bangla-voice -- --test
	$(Q)$(PYTHON) scripts/run_benchmarks.py --quick

.PHONY: lint
lint: ## Run strict Clippy (-D warnings) across workspace and available cross-targets
	$(Q)$(call log_step,Running Clippy (-D warnings) across workspace...)
	$(Q)$(CARGO) clippy $(CARGO_V) --workspace --all-targets -- -D warnings
	$(Q)if command -v rustup >/dev/null 2>&1; then \
		installed="$$(rustup target list --installed 2>/dev/null || true)"; \
		if printf '%s\n' "$$installed" | grep -qx "x86_64-pc-windows-gnu"; then \
			$(CARGO) clippy $(CARGO_V) -p bangla-windows-tsf -p bangla-voice -p bangla-gui-support -p bangla-gui --target x86_64-pc-windows-gnu --all-targets -- -D warnings; \
		fi; \
		for mac_t in aarch64-apple-darwin x86_64-apple-darwin; do \
			if printf '%s\n' "$$installed" | grep -qx "$$mac_t"; then \
				$(CARGO) clippy $(CARGO_V) -p bangla-ffi --target "$$mac_t" -- -D warnings; \
			fi; \
		done; \
	fi
	$(Q)$(call log_ok,Clippy clean with zero warnings)

.PHONY: version-check
version-check: ## Verify the canonical Cargo version renders into platform metadata
	$(Q)$(call log_step,Checking dynamic product-version metadata ($(PROJECT_VERSION))...)
	$(Q)sed "s|@SHADHIN_VERSION@|$(PROJECT_VERSION)|g" platforms/linux-ibus/data/shadhin.xml | \
		$(PYTHON) -c 'import sys, xml.etree.ElementTree as ET; root=ET.parse(sys.stdin).getroot(); version=root.findtext("version"); expected=sys.argv[1]; assert version == expected, f"IBus version {version!r} != {expected!r}"' "$(PROJECT_VERSION)"
	$(Q)sed "s|@SHADHIN_VERSION@|$(PROJECT_VERSION)|g" platforms/macos-imk/Resources/Info.plist | \
		$(PYTHON) -c 'import plistlib, sys; version=plistlib.loads(sys.stdin.buffer.read())["CFBundleShortVersionString"]; expected=sys.argv[1]; assert version == expected, f"macOS bundle version {version!r} != {expected!r}"' "$(PROJECT_VERSION)"
	$(Q)$(call log_ok,Platform metadata resolves to $(PROJECT_VERSION))

.PHONY: check
check: lint ffi-header-check safety-audit version-check ## Run fast static validation (Clippy, GUI check, FFI parity, safety audit)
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
            code = re.sub(r"//.*", "", l)
            if re.search(r"\.(unwrap|expect)\(|\b(panic|todo|unimplemented|unreachable)!\(", code):
                prod_panics.append(f"{p}:{i}")
assert not prod_panics, f"Production unwrap/expect/panic found in core/engine: {prod_panics}"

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
		$(MAKE) test-fcitx5 V=$(V); \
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
		$(call log_warn,Fcitx5Core headers/cmake missing -> Debian/Ubuntu: libfcitx5core-dev; Fedora/openSUSE: fcitx5-devel; Arch: fcitx5); \
		exit 1; \
	fi
	$(Q)$(call log_step,Building release libbangla_ffi.a + Shadhin Fcitx5 C++20 addon...)
	$(Q)$(CARGO) build --release $(CARGO_V) -p bangla-ffi
	$(Q)if command -v $(CMAKE) >/dev/null 2>&1 && ( \
			$(PKG_CONFIG) --exists Fcitx5Core 2>/dev/null || \
			[ -d /usr/lib/x86_64-linux-gnu/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/aarch64-linux-gnu/cmake/Fcitx5Core ] || \
			[ -d /usr/lib64/cmake/Fcitx5Core ] || \
			[ -d /usr/lib/cmake/Fcitx5Core ] || \
			[ -d /usr/local/lib64/cmake/Fcitx5Core ] || \
			[ -d /usr/local/lib/cmake/Fcitx5Core ] ); then \
		$(CMAKE) -S platforms/linux-fcitx5 -B "$(FCITX5_BUILD_DIR)"; \
		$(CMAKE) --build "$(FCITX5_BUILD_DIR)" --parallel; \
	else \
		inc_root="$(FCITX5_SYSROOT)/usr/include/Fcitx5"; \
		if [ -d /usr/include/Fcitx5/Core ]; then inc_root="/usr/include/Fcitx5"; fi; \
		multiarch="x86_64-linux-gnu"; \
		if [ "$(HOST_ARCH)" = "aarch64" ] || [ "$(HOST_ARCH)" = "arm64" ]; then multiarch="aarch64-linux-gnu"; fi; \
		core_so=""; \
		for f in /usr/lib/$$multiarch/libFcitx5Core.so.* /usr/lib64/libFcitx5Core.so.* /usr/lib/libFcitx5Core.so.*; do \
			if [ -e "$$f" ]; then core_so="$$f"; break; fi; \
		done; \
		utils_so=""; \
		for f in /usr/lib/$$multiarch/libFcitx5Utils.so.* /usr/lib64/libFcitx5Utils.so.* /usr/lib/libFcitx5Utils.so.*; do \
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

.PHONY: test-fcitx5
test-fcitx5: build-ffi ## Compile and run standalone C++20 Fcitx5 UTF-8 & FFI helper tests
	$(Q)$(call log_step,Building and running Fcitx5 C++ helper/FFI test...)
	$(Q)$(CARGO) build --release $(CARGO_V) -p bangla-ffi
	$(Q)mkdir -p "$(FCITX5_BUILD_DIR)"
	$(Q)g++ -std=c++20 -O2 -Wall -Wextra -Werror \
		-Icore/bangla-ffi/include \
		-Iplatforms/linux-fcitx5/src \
		platforms/linux-fcitx5/tests/fcitx5_addon_test.cpp \
		target/release/libbangla_ffi.a \
		-lpthread -ldl -lm -o "$(FCITX5_BUILD_DIR)/fcitx5_addon_test"
	$(Q)"$(FCITX5_BUILD_DIR)/fcitx5_addon_test"
	$(Q)$(call log_ok,Fcitx5 C++ test suite passed)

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

.PHONY: icons
icons: ## Regenerate Windows shadhin.ico and macOS Shadhin.png from data/icons/shadhin.svg
	$(Q)$(call log_step,Exporting Windows .ico & macOS .png from data/icons/shadhin.svg...)
	$(Q)$(CARGO) run $(CARGO_V) -p bangla-gui-support --example export_shadhin_icons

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
	$(Q)$(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$(XDG_BIN_HOME)/shadhin-enable-input"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/status/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(XDG_DATA_HOME)/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
	$(Q)$(INSTALL) -m 644 "$(DICT_OUT)" "$(XDG_DATA_HOME)/shadhin/bn_seed.fst"
	$(Q)sed -e "s|/usr/lib/shadhin/bangla-ibus|$(XDG_BIN_HOME)/bangla-ibus|g" \
		-e "s|@SHADHIN_VERSION@|$(PROJECT_VERSION)|g" \
		platforms/linux-ibus/data/shadhin.xml > "$(XDG_DATA_HOME)/ibus/component/shadhin.xml"
	$(Q)rm -f "$(XDG_DATA_HOME)/ibus/component/bangla.xml" "$(XDG_DATA_HOME)/applications/bangla-ime.desktop"
	$(Q)if [ -x "$(TARGET_DIR)/shadhin" ]; then \
		$(INSTALL) -m 755 "$(TARGET_DIR)/shadhin" "$(XDG_BIN_HOME)/shadhin"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=%s/shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\n' \
			"$(XDG_BIN_HOME)" > "$(XDG_DATA_HOME)/applications/shadhin.desktop"; \
		chmod 644 "$(XDG_DATA_HOME)/applications/shadhin.desktop"; \
	else \
		$(call log_warn,Skipping shadhin binary & launcher entry (not built)); \
	fi
	$(Q)if command -v update-desktop-database >/dev/null 2>&1; then \
		update-desktop-database -q "$(XDG_DATA_HOME)/applications" || true; \
	fi
	$(Q)if command -v gtk-update-icon-cache >/dev/null 2>&1; then \
		gtk-update-icon-cache -q -t -f "$(XDG_DATA_HOME)/icons/hicolor" || true; \
	fi
	$(Q)$(call log_ok,User installation complete (run `ibus restart` on GNOME/X11 if using IBus))

.PHONY: uninstall-user
uninstall-user: ## Remove ~/.local binaries, IBus XML, FST dict & desktop entry
	$(Q)$(call log_step,Removing user installation from $(XDG_BIN_HOME) & $(XDG_DATA_HOME)...)
	$(Q)rm -f \
		"$(XDG_BIN_HOME)/bangla-ibus" \
		"$(XDG_BIN_HOME)/bangla-wayland" \
		"$(XDG_BIN_HOME)/bangla_voice_cli" \
		"$(XDG_BIN_HOME)/bangla-voice-cli" \
		"$(XDG_BIN_HOME)/shadhin-enable-input" \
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
		"$(DESTDIR)$(DATADIR)/fonts/shadhin" \
		"$(DESTDIR)$(DATADIR)/ibus/component" \
		"$(DESTDIR)$(DATADIR)/applications" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status" \
		"$(DESTDIR)$(DATADIR)/pixmaps"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-ibus$(EXE_EXT)" "$(DESTDIR)$(LIBDIR)/shadhin/bangla-ibus$(EXE_EXT)"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla-wayland$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/bangla-wayland$(EXE_EXT)"
	$(Q)$(INSTALL) -m 755 "$(TARGET_DIR)/bangla_voice_cli$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/bangla-voice-cli$(EXE_EXT)"
	$(Q)if [ "$(HOST_OS)" = "Linux" ]; then $(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$(DESTDIR)$(BINDIR)/shadhin-enable-input"; fi
	$(Q)if [ -f "$(FFI_STATIC_LIB)" ]; then $(INSTALL) -m 644 "$(FFI_STATIC_LIB)" "$(DESTDIR)$(LIBDIR)/libbangla_ffi.a"; fi
	$(Q)if [ -f "$(FFI_SHARED_LIB)" ]; then $(INSTALL) -m 755 "$(FFI_SHARED_LIB)" "$(DESTDIR)$(LIBDIR)/libbangla_ffi.$(SHLIB_EXT)"; fi
	$(Q)$(INSTALL) -m 644 "$(FFI_HEADER_CORE)" "$(DESTDIR)$(INCLUDEDIR)/bangla_core.h"
	$(Q)$(INSTALL) -m 644 "$(DICT_OUT)" "$(DESTDIR)$(DATADIR)/shadhin/bn_seed.fst"
	$(Q)$(INSTALL) -m 644 packaging/linux/99-shadhin-bengali.conf "$(DESTDIR)$(DATADIR)/shadhin/99-shadhin-bengali.conf"
	$(Q)$(INSTALL) -m 644 data/fonts/NotoSansBengali-Regular.ttf "$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansBengali-Regular.ttf"
	$(Q)$(INSTALL) -m 644 data/fonts/NotoSansBengali-Bold.ttf "$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansBengali-Bold.ttf"
	$(Q)$(INSTALL) -m 644 data/fonts/OFL-NotoSansBengali.txt "$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-NotoSansBengali.txt"
	$(Q)$(INSTALL) -m 644 data/fonts/Kalpurush.ttf "$(DESTDIR)$(DATADIR)/fonts/shadhin/Kalpurush.ttf"
	$(Q)$(INSTALL) -m 644 data/fonts/OFL-Kalpurush.txt "$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-Kalpurush.txt"
	$(Q)$(INSTALL) -m 644 data/fonts/NotoSansSylotiNagri-Regular.ttf "$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf"
	$(Q)$(INSTALL) -m 644 data/fonts/OFL-NotoSansSylotiNagri.txt "$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-NotoSansSylotiNagri.txt"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
	$(Q)$(INSTALL) -m 644 data/icons/shadhin.svg "$(DESTDIR)$(DATADIR)/pixmaps/shadhin.svg"
	$(Q)sed -e "s|/usr/lib/shadhin/bangla-ibus|$(LIBDIR)/shadhin/bangla-ibus|g" \
		-e "s|@SHADHIN_VERSION@|$(PROJECT_VERSION)|g" \
		platforms/linux-ibus/data/shadhin.xml > "$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml"
	$(Q)chmod 644 "$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml"
	$(Q)if [ -x "$(TARGET_DIR)/shadhin$(EXE_EXT)" ]; then \
		$(INSTALL) -m 755 "$(TARGET_DIR)/shadhin$(EXE_EXT)" "$(DESTDIR)$(BINDIR)/shadhin$(EXE_EXT)"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=%s/shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\n' \
			"$(BINDIR)" > "$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"; \
		chmod 644 "$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"; \
	fi
	$(Q)if [ -f "$(FCITX5_BUILD_DIR)/libshadhin.so" ]; then \
		pc_addondir="$$($(PKG_CONFIG) --variable=addondir Fcitx5Core 2>/dev/null || true)"; \
		multiarch=$$(dpkg-architecture -qDEB_HOST_MULTIARCH 2>/dev/null || case "$(HOST_ARCH)" in aarch64|arm64) echo aarch64-linux-gnu ;; *) echo x86_64-linux-gnu ;; esac); \
		if [ "$(LIBDIR)" = "$(PREFIX)/lib64" ] || [ -d /usr/lib64/fcitx5 ]; then \
			fcitx_addon_dir="$(LIBDIR)/fcitx5"; \
		elif [ -n "$$pc_addondir" ]; then \
			fcitx_addon_dir="$(PREFIX)$${pc_addondir#/usr}"; \
		elif [ -d "/usr/lib/$$multiarch/fcitx5" ]; then \
			fcitx_addon_dir="$(PREFIX)/lib/$$multiarch/fcitx5"; \
		elif [ -d /usr/lib/fcitx5 ]; then \
			fcitx_addon_dir="$(LIBDIR)/fcitx5"; \
		else \
			fcitx_addon_dir="$(PREFIX)/lib/$$multiarch/fcitx5"; \
		fi; \
		$(INSTALL) -d "$(DESTDIR)$$fcitx_addon_dir" "$(DESTDIR)$(DATADIR)/fcitx5/addon" "$(DESTDIR)$(DATADIR)/fcitx5/inputmethod"; \
		$(INSTALL) -m 755 "$(FCITX5_BUILD_DIR)/libshadhin.so" "$(DESTDIR)$$fcitx_addon_dir/libshadhin.so"; \
		$(INSTALL) -m 644 "$(FCITX5_BUILD_DIR)/shadhin-addon.conf" "$(DESTDIR)$(DATADIR)/fcitx5/addon/shadhin.conf"; \
		$(INSTALL) -m 644 platforms/linux-fcitx5/data/shadhin.conf "$(DESTDIR)$(DATADIR)/fcitx5/inputmethod/shadhin.conf"; \
	fi
	$(Q)if [ -z "$(DESTDIR)" ] && [ "$(HOST_OS)" = "Linux" ] && [ "$$(id -u)" -eq 0 ] && [ -x "$(BINDIR)/shadhin-enable-input" ]; then \
		"$(BINDIR)/shadhin-enable-input" --system-sessions || true; \
	fi
	$(Q)$(call log_ok,Installation staged under $(DESTDIR)$(PREFIX))

.PHONY: uninstall
uninstall: ## Remove installed artifacts under $(DESTDIR)$(PREFIX)
	$(Q)$(call log_step,Removing files under $(DESTDIR)$(PREFIX)...)
	$(Q)rm -f \
		"$(DESTDIR)$(LIBDIR)/shadhin/bangla-ibus$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/bangla-wayland$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/bangla-voice-cli$(EXE_EXT)" \
		"$(DESTDIR)$(BINDIR)/shadhin-enable-input" \
		"$(DESTDIR)$(BINDIR)/shadhin$(EXE_EXT)" \
		"$(DESTDIR)$(LIBDIR)/libbangla_ffi.a" \
		"$(DESTDIR)$(LIBDIR)/libbangla_ffi.$(SHLIB_EXT)" \
		"$(DESTDIR)$(INCLUDEDIR)/bangla_core.h" \
		"$(DESTDIR)$(DATADIR)/shadhin/bn_seed.fst" \
		"$(DESTDIR)$(DATADIR)/shadhin/99-shadhin-bengali.conf" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansBengali-Regular.ttf" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansBengali-Bold.ttf" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-NotoSansBengali.txt" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/Kalpurush.ttf" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-Kalpurush.txt" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf" \
		"$(DESTDIR)$(DATADIR)/fonts/shadhin/OFL-NotoSansSylotiNagri.txt" \
		"$(DESTDIR)$(DATADIR)/ibus/component/shadhin.xml" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/status/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/fcitx-shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/pixmaps/shadhin.svg" \
		"$(DESTDIR)$(DATADIR)/applications/shadhin.desktop"
	$(Q)rmdir "$(DESTDIR)$(LIBDIR)/shadhin" "$(DESTDIR)$(DATADIR)/shadhin" "$(DESTDIR)$(DATADIR)/fonts/shadhin" 2>/dev/null || true
	$(Q)$(call log_ok,Uninstall complete)

.PHONY: dist
dist: build dict ffi-header-check ## Stage portable cross-distro release tarball & SHA-256 checksum under $(DIST_DIR)
	$(Q)if [ "$(HOST_OS)" = "Linux" ] && $(probe_fcitx5); then \
		$(MAKE) build-fcitx5 V=$(V) || true; \
	fi
	$(Q)os_slug="$$(printf '%s' "$(HOST_OS)" | tr '[:upper:]' '[:lower:]')"; \
	pkg_name="shadhin-$${os_slug}-$(HOST_ARCH)"; \
	stage="$(DIST_DIR)/$$pkg_name"; \
	tarball="$(DIST_DIR)/$$pkg_name.tar.gz"; \
	$(call log_step,Staging distribution archive -> $$tarball...); \
	rm -rf "$$stage"; \
	mkdir -p "$$stage/bin" "$$stage/lib" "$$stage/include" "$$stage/share/shadhin" "$$stage/share/fonts/shadhin" "$$stage/share/ibus/component" \
		"$$stage/share/applications" "$$stage/share/icons/hicolor/scalable/apps" "$$stage/share/icons/hicolor/scalable/status" "$$stage/share/pixmaps"; \
	cp "$(TARGET_DIR)/bangla-ibus$(EXE_EXT)" "$$stage/bin/"; \
	cp "$(TARGET_DIR)/bangla-wayland$(EXE_EXT)" "$$stage/bin/"; \
	cp "$(TARGET_DIR)/bangla_voice_cli$(EXE_EXT)" "$$stage/bin/bangla-voice-cli$(EXE_EXT)"; \
	if [ -x "$(TARGET_DIR)/shadhin$(EXE_EXT)" ]; then cp "$(TARGET_DIR)/shadhin$(EXE_EXT)" "$$stage/bin/"; fi; \
	if [ "$(HOST_OS)" = "Linux" ]; then \
		$(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$$stage/bin/shadhin-enable-input"; \
		$(INSTALL) -m 755 packaging/activation/linux-activate.sh "$$stage/bin/shadhin-activate"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\n' \
			> "$$stage/share/applications/shadhin.desktop"; \
		chmod 644 "$$stage/share/applications/shadhin.desktop"; \
	fi; \
	cp "$(FFI_STATIC_LIB)" "$$stage/lib/"; \
	if [ -f "$(FFI_SHARED_LIB)" ]; then cp "$(FFI_SHARED_LIB)" "$$stage/lib/"; fi; \
	cp "$(FFI_HEADER_CORE)" "$$stage/include/"; \
	cp "$(DICT_OUT)" "$$stage/share/shadhin/bn_seed.fst"; \
	cp packaging/linux/99-shadhin-bengali.conf "$$stage/share/shadhin/99-shadhin-bengali.conf"; \
	cp data/fonts/NotoSansBengali-Regular.ttf "$$stage/share/fonts/shadhin/NotoSansBengali-Regular.ttf"; \
	cp data/fonts/NotoSansBengali-Bold.ttf "$$stage/share/fonts/shadhin/NotoSansBengali-Bold.ttf"; \
	cp data/fonts/OFL-NotoSansBengali.txt "$$stage/share/fonts/shadhin/OFL-NotoSansBengali.txt"; \
	cp data/fonts/Kalpurush.ttf "$$stage/share/fonts/shadhin/Kalpurush.ttf"; \
	cp data/fonts/OFL-Kalpurush.txt "$$stage/share/fonts/shadhin/OFL-Kalpurush.txt"; \
	cp data/fonts/NotoSansSylotiNagri-Regular.ttf "$$stage/share/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf"; \
	cp data/fonts/OFL-NotoSansSylotiNagri.txt "$$stage/share/fonts/shadhin/OFL-NotoSansSylotiNagri.txt"; \
	sed "s|@SHADHIN_VERSION@|$(PROJECT_VERSION)|g" platforms/linux-ibus/data/shadhin.xml \
		> "$$stage/share/ibus/component/shadhin.xml"; \
	cp data/icons/shadhin.svg "$$stage/share/icons/hicolor/scalable/apps/shadhin.svg"; \
	cp data/icons/shadhin.svg "$$stage/share/icons/hicolor/scalable/status/shadhin.svg"; \
	cp data/icons/shadhin.svg "$$stage/share/icons/hicolor/scalable/apps/fcitx-shadhin.svg"; \
	cp data/icons/shadhin.svg "$$stage/share/pixmaps/shadhin.svg"; \
	if [ -f "$(FCITX5_BUILD_DIR)/libshadhin.so" ]; then \
		mkdir -p "$$stage/lib/fcitx5" "$$stage/share/fcitx5/addon" "$$stage/share/fcitx5/inputmethod"; \
		cp "$(FCITX5_BUILD_DIR)/libshadhin.so" "$$stage/lib/fcitx5/"; \
		cp "$(FCITX5_BUILD_DIR)/shadhin-addon.conf" "$$stage/share/fcitx5/addon/shadhin.conf"; \
		cp platforms/linux-fcitx5/data/shadhin.conf "$$stage/share/fcitx5/inputmethod/shadhin.conf"; \
	fi; \
	if [ "$(HOST_OS)" = "Linux" ]; then \
		$(INSTALL) -m 755 packaging/linux/tarball-install.sh "$$stage/install.sh"; \
		$(INSTALL) -m 755 packaging/linux/tarball-uninstall.sh "$$stage/uninstall.sh"; \
	fi; \
	cp README.md LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md "$$stage/"; \
	tar -C "$(DIST_DIR)" -czf "$$tarball" "$$pkg_name"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "$$pkg_name.tar.gz" > "$$pkg_name.tar.gz.sha256"); \
	elif command -v shasum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && shasum -a 256 "$$pkg_name.tar.gz" > "$$pkg_name.tar.gz.sha256"); \
	fi; \
	rm -rf "$$stage"; \
	$(call log_ok,Created $$tarball)

.PHONY: deb
deb: build dict ffi-header-check ## Build zero-setup Debian/Ubuntu/Mint/Deepin .deb package under $(DIST_DIR)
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
	file_arch=$$(case "$$deb_arch" in amd64) echo x86_64 ;; arm64) echo aarch64 ;; *) echo "$$deb_arch" ;; esac); \
	pkg_ver="$(PROJECT_VERSION)"; \
	stage="$(DIST_DIR)/deb-stage-$$deb_arch"; \
	deb_out="$(DIST_DIR)/shadhin-linux-$${file_arch}.deb"; \
	$(call log_step,Building Debian package -> $$deb_out...); \
	rm -rf "$$stage"; \
	mkdir -p "$$stage/DEBIAN" "$$stage/etc/xdg/autostart" "$$stage/etc/fonts/conf.d" "$(DIST_DIR)"; \
	$(MAKE) install DESTDIR="$$stage" PREFIX=/usr PROFILE=$(PROFILE) V=$(V); \
	$(INSTALL) -m 644 packaging/linux/99-shadhin-bengali.conf "$$stage/etc/fonts/conf.d/99-shadhin-bengali.conf"; \
	if [ "$(ALLOW_NO_FCITX5)" != "1" ]; then \
		if [ ! -f "$$stage/usr/share/fcitx5/addon/shadhin.conf" ] || [ ! -f "$$stage/usr/share/fcitx5/inputmethod/shadhin.conf" ] || [ -z "$$(find "$$stage/usr" -name libshadhin.so 2>/dev/null)" ]; then \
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
	printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=/usr/bin/shadhin --tray\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\nX-GNOME-Autostart-enabled=true\n' \
		> "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	chmod 644 "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	printf 'Package: shadhin\nVersion: %s\nSection: utils\nPriority: optional\nArchitecture: %s\nMaintainer: Shadhin Contributors <dev@shadhin.local>\nReplaces: bangla-ime\nBreaks: bangla-ime\nProvides: bangla-ime\nDepends: libxcb1, libxkbcommon0, libxkbcommon-x11-0\nRecommends: fcitx5 | ibus, fonts-noto-core | fonts-beng | fonts-lohit-beng-bengali, fcitx5-frontend-qt5 | fcitx5-frontend-qt6\nDescription: Shadhin offline-first Bengali IME and Voice engine\n Press F12 in any application to toggle English pass-through and বাংলা.\n Supports Phonetic, Probhat, Jatiya, Smart Word-Guess Cache, and Voice.\n' \
		"$$pkg_ver" "$$deb_arch" > "$$stage/DEBIAN/control"; \
	printf '#!/bin/sh\nset -e\nif command -v update-desktop-database >/dev/null 2>&1; then\n  update-desktop-database -q /usr/share/applications || true\nfi\nif command -v gtk-update-icon-cache >/dev/null 2>&1; then\n  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\nfi\nif command -v fc-cache >/dev/null 2>&1; then\n  fc-cache -f >/dev/null 2>&1 || true\nfi\nif command -v ibus >/dev/null 2>&1; then\n  ibus write-cache --system >/dev/null 2>&1 || true\nfi\nif command -v fcitx5-remote >/dev/null 2>&1; then\n  fcitx5-remote -r >/dev/null 2>&1 || true\nfi\nif [ -x /usr/bin/shadhin-enable-input ]; then\n  /usr/bin/shadhin-enable-input --system-sessions || true\nfi\nexit 0\n' \
		> "$$stage/DEBIAN/postinst"; \
	printf '#!/bin/sh\nset -e\nif [ "$$1" = "remove" ] || [ "$$1" = "deconfigure" ]; then\n  pkill -x shadhin >/dev/null 2>&1 || true\n  pkill -x bangla-wayland >/dev/null 2>&1 || true\n  pkill -x bangla-ibus >/dev/null 2>&1 || true\nfi\nexit 0\n' \
		> "$$stage/DEBIAN/prerm"; \
	printf '#!/bin/sh\nset -e\nif command -v update-desktop-database >/dev/null 2>&1; then\n  update-desktop-database -q /usr/share/applications || true\nfi\nif command -v gtk-update-icon-cache >/dev/null 2>&1; then\n  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\nfi\nif command -v fc-cache >/dev/null 2>&1; then\n  fc-cache -f >/dev/null 2>&1 || true\nfi\nif command -v ibus >/dev/null 2>&1; then\n  ibus write-cache --system >/dev/null 2>&1 || true\nfi\nif command -v fcitx5-remote >/dev/null 2>&1; then\n  fcitx5-remote -r >/dev/null 2>&1 || true\nfi\nexit 0\n' \
		> "$$stage/DEBIAN/postrm"; \
	chmod 755 "$$stage/DEBIAN/postinst" "$$stage/DEBIAN/prerm" "$$stage/DEBIAN/postrm"; \
	dpkg-deb --build --root-owner-group "$$stage" "$$deb_out"; \
	rm -rf "$$stage"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "shadhin-linux-$${file_arch}.deb" > "shadhin-linux-$${file_arch}.deb.sha256"); \
	fi; \
	$(call log_ok,Created $$deb_out)

.PHONY: rpm
rpm: build dict ffi-header-check ## Build Fedora/RHEL/openSUSE/Mageia .rpm package under $(DIST_DIR)
	$(Q)if ! command -v $(RPMBUILD) >/dev/null 2>&1; then \
		$(call log_warn,$(RPMBUILD) not installed -> Debian/Ubuntu: sudo apt-get install -y rpm | Fedora: sudo dnf install -y rpm-build | openSUSE: sudo zypper install -y rpm-build | Arch: sudo pacman -S rpm-tools); \
		exit 1; \
	fi
	$(Q)if [ "$(HOST_OS)" = "Linux" ] && [ "$(ALLOW_NO_FCITX5)" != "1" ]; then \
		$(MAKE) build-fcitx5 V=$(V); \
	elif [ "$(HOST_OS)" = "Linux" ] && $(probe_fcitx5); then \
		$(MAKE) build-fcitx5 V=$(V); \
	fi
	$(Q)rpm_arch=$$(rpm --eval '%{_target_cpu}' 2>/dev/null || case "$(HOST_ARCH)" in aarch64|arm64) echo aarch64 ;; *) echo x86_64 ;; esac); \
	rpm_libdir=$$(rpm --eval '%{_libdir}' 2>/dev/null || echo /usr/lib64); \
	pkg_ver="$(PROJECT_VERSION)"; \
	stage="$(DIST_DIR)/rpm-stage-$$rpm_arch"; \
	rpm_top="$(DIST_DIR)/rpmbuild-$$rpm_arch"; \
	with_fcitx5=0; \
	if [ -f "$(FCITX5_BUILD_DIR)/libshadhin.so" ]; then with_fcitx5=1; fi; \
	if [ "$(ALLOW_NO_FCITX5)" != "1" ] && [ "$$with_fcitx5" != "1" ]; then \
		$(call log_warn,Fcitx5 addon artifacts missing in rpm staging! Pass ALLOW_NO_FCITX5=1 only for non-Fcitx5 builds.); \
		exit 1; \
	fi; \
	$(call log_step,Staging RPM layout (libdir=$$rpm_libdir, fcitx5=$$with_fcitx5)...); \
	rm -rf "$$stage" "$$rpm_top"; \
	mkdir -p "$$stage/etc/xdg/autostart" "$$stage/etc/fonts/conf.d" "$$rpm_top/BUILD" "$$rpm_top/RPMS" "$$rpm_top/SOURCES" "$$rpm_top/SPECS" "$$rpm_top/SRPMS" "$(DIST_DIR)"; \
	$(MAKE) install DESTDIR="$$stage" PREFIX=/usr LIBDIR="$$rpm_libdir" PROFILE=$(PROFILE) V=$(V); \
	$(INSTALL) -m 644 packaging/linux/99-shadhin-bengali.conf "$$stage/etc/fonts/conf.d/99-shadhin-bengali.conf"; \
	if [ ! -x "$$stage/usr/bin/shadhin" ]; then \
		$(call log_warn,Shadhin GUI binary missing in rpm staging!); \
		exit 1; \
	fi; \
	$(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$$stage/usr/bin/shadhin-enable-input"; \
	printf '[Desktop Entry]\nType=Application\nName=Shadhin Input Setup\nComment=Enables Shadhin input source for zero-setup F12 typing\nExec=/usr/bin/shadhin-enable-input --no-gui\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n' \
		> "$$stage/etc/xdg/autostart/shadhin-setup.desktop"; \
	printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=/usr/bin/shadhin --tray\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\nX-GNOME-Autostart-enabled=true\n' \
		> "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	chmod 644 "$$stage/etc/xdg/autostart/shadhin-setup.desktop" "$$stage/etc/xdg/autostart/shadhin.desktop"; \
	$(RPMBUILD) -bb \
		--define "_topdir $$(pwd)/$$rpm_top" \
		--define "_rpmdir $$(pwd)/$(DIST_DIR)" \
		--define "_stage_dir $$(pwd)/$$stage" \
		--define "_ver $$pkg_ver" \
		--define "_with_fcitx5 $$with_fcitx5" \
		--define "_rpmfilename %%{NAME}-%%{VERSION}-1.%%{ARCH}.rpm" \
		packaging/linux/shadhin.spec; \
	rm -rf "$$stage" "$$rpm_top"; \
	rpm_built="$(DIST_DIR)/shadhin-$${pkg_ver}-1.$${rpm_arch}.rpm"; \
	rpm_out="$(DIST_DIR)/shadhin-linux-$${rpm_arch}.rpm"; \
	if [ -f "$$rpm_built" ]; then mv -f "$$rpm_built" "$$rpm_out"; fi; \
	if [ -f "$$rpm_out" ] && command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "shadhin-linux-$${rpm_arch}.rpm" > "shadhin-linux-$${rpm_arch}.rpm.sha256"); \
	fi; \
	$(call log_ok,Created $$rpm_out)

.PHONY: appdir
appdir: build dict ffi-header-check ## Stage portable cross-distro AppDir under $(DIST_DIR)
	$(Q)if [ "$(HOST_OS)" != "Linux" ]; then \
		$(call log_warn,AppDir/AppImage packaging targets Linux hosts); \
		exit 1; \
	fi
	$(Q)pkg_ver="$(PROJECT_VERSION)"; \
	app_arch="$$(uname -m 2>/dev/null || echo $(HOST_ARCH))"; \
	appdir="$(DIST_DIR)/shadhin-linux-$${app_arch}.AppDir"; \
	$(call log_step,Staging portable AppDir -> $$appdir...); \
	rm -rf "$$appdir"; \
	mkdir -p "$$appdir/usr/bin" "$$appdir/usr/share/icons/hicolor/128x128/apps" "$(DIST_DIR)"; \
	$(MAKE) install DESTDIR="$$appdir" PREFIX=/usr LIBDIR=/usr/lib PROFILE=$(PROFILE) V=$(V); \
	if [ ! -x "$$appdir/usr/bin/shadhin" ]; then \
		$(call log_warn,Shadhin GUI binary missing in AppDir staging!); \
		exit 1; \
	fi; \
	if [ -x "$$appdir/usr/lib/shadhin/bangla-ibus" ]; then \
		mv "$$appdir/usr/lib/shadhin/bangla-ibus" "$$appdir/usr/bin/bangla-ibus"; \
		rmdir "$$appdir/usr/lib/shadhin" 2>/dev/null || true; \
	fi; \
	sed -i "s|/usr/lib/shadhin/bangla-ibus|/usr/bin/bangla-ibus|g" "$$appdir/usr/share/ibus/component/shadhin.xml"; \
	$(INSTALL) -m 755 scripts/shadhin-enable-input.sh "$$appdir/usr/bin/shadhin-enable-input"; \
	$(INSTALL) -m 755 packaging/linux/AppRun "$$appdir/AppRun"; \
	$(INSTALL) -m 644 data/icons/shadhin.svg "$$appdir/shadhin.svg"; \
	$(INSTALL) -m 644 platforms/macos-imk/Resources/Shadhin.png "$$appdir/.DirIcon"; \
	$(INSTALL) -m 644 platforms/macos-imk/Resources/Shadhin.png "$$appdir/usr/share/icons/hicolor/128x128/apps/shadhin.png"; \
	printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\nX-AppImage-Version=%s\n' \
		"$$pkg_ver" > "$$appdir/shadhin.desktop"; \
	cp "$$appdir/shadhin.desktop" "$$appdir/usr/share/applications/shadhin.desktop"; \
	chmod 644 "$$appdir/shadhin.desktop" "$$appdir/usr/share/applications/shadhin.desktop"; \
	if command -v desktop-file-validate >/dev/null 2>&1; then \
		desktop-file-validate "$$appdir/shadhin.desktop"; \
	fi; \
	$(call log_ok,Staged $$appdir)

.PHONY: appimage
appimage: appdir ## Build universal single-file .AppImage (uses appimagetool or APPIMAGE_RUNTIME + mksquashfs)
	$(Q)app_arch="$$(uname -m 2>/dev/null || echo $(HOST_ARCH))"; \
	appdir="$(DIST_DIR)/shadhin-linux-$${app_arch}.AppDir"; \
	out_appimage="$(DIST_DIR)/shadhin-linux-$${app_arch}.AppImage"; \
	if command -v $(APPIMAGETOOL) >/dev/null 2>&1; then \
		$(call log_step,Packaging AppImage via $(APPIMAGETOOL) -> $$out_appimage...); \
		ARCH="$$app_arch" $(APPIMAGETOOL) --no-appstream "$$appdir" "$$out_appimage"; \
	elif [ -n "$(APPIMAGE_RUNTIME)" ] && [ -f "$(APPIMAGE_RUNTIME)" ] && command -v mksquashfs >/dev/null 2>&1; then \
		$(call log_step,Packaging AppImage via APPIMAGE_RUNTIME + mksquashfs -> $$out_appimage...); \
		sqfs="$(DIST_DIR)/shadhin-linux-$${app_arch}.AppDir.squashfs"; \
		rm -f "$$sqfs" "$$out_appimage"; \
		mksquashfs "$$appdir" "$$sqfs" -root-owned -noappend -comp zstd >/dev/null 2>&1 || mksquashfs "$$appdir" "$$sqfs" -root-owned -noappend >/dev/null; \
		cat "$(APPIMAGE_RUNTIME)" "$$sqfs" > "$$out_appimage"; \
		chmod 755 "$$out_appimage"; \
		rm -f "$$sqfs"; \
	else \
		if command -v mksquashfs >/dev/null 2>&1; then \
			sqfs="$(DIST_DIR)/shadhin-linux-$${app_arch}.AppDir.squashfs"; \
			mksquashfs "$$appdir" "$$sqfs" -root-owned -noappend >/dev/null; \
			$(call log_warn,Built $$appdir + $$sqfs; install appimagetool or pass APPIMAGE_RUNTIME=/path/to/runtime-x86_64 to finalize .AppImage); \
		else \
			$(call log_warn,Built $$appdir; install appimagetool (or set APPIMAGE_RUNTIME + mksquashfs) to package .AppImage); \
		fi; \
		exit 1; \
	fi; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "shadhin-linux-$${app_arch}.AppImage" > "shadhin-linux-$${app_arch}.AppImage.sha256"); \
	fi; \
	$(call log_ok,Created $$out_appimage)

.PHONY: arch-pkg
arch-pkg: ## Stage Arch/Manjaro PKGBUILD bundle under $(DIST_DIR)/arch-pkg (and run makepkg if available)
	$(Q)pkg_ver="$(PROJECT_VERSION)"; \
	arch_dir="$(DIST_DIR)/arch-pkg"; \
	src_tar="shadhin-$${pkg_ver}.tar.gz"; \
	$(call log_step,Staging Arch Linux PKGBUILD bundle -> $$arch_dir...); \
	rm -rf "$$arch_dir"; \
	mkdir -p "$$arch_dir"; \
	tar --exclude='./target' --exclude='./.git' --exclude='./.cache' \
		--transform="s|^\.|shadhin-$${pkg_ver}|" -czf "$$arch_dir/$$src_tar" .; \
	cp packaging/linux/PKGBUILD packaging/linux/shadhin.install "$$arch_dir/"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		src_sha=$$(sha256sum "$$arch_dir/$$src_tar" | awk '{print $$1}'); \
		sed -i "s|^pkgver=.*|pkgver=$${pkg_ver}|; s|^sha256sums=.*|sha256sums=('$${src_sha}')|" "$$arch_dir/PKGBUILD"; \
	fi; \
	if command -v makepkg >/dev/null 2>&1 && [ "$$(id -u)" -ne 0 ]; then \
		(cd "$$arch_dir" && makepkg -f --noconfirm); \
		$(call log_ok,Built Arch package in $$arch_dir); \
	else \
		$(call log_ok,Staged ready-to-build Arch PKGBUILD in $$arch_dir (run: cd $$arch_dir && makepkg -si)); \
	fi

.PHONY: desktop-validate
desktop-validate: ## Validate Linux scripts, IBus XML, RPM spec, PKGBUILD & desktop entries
	$(Q)$(call log_step,Validating Linux packaging manifests and scripts...); \
	bash -n scripts/install-linux.sh scripts/shadhin-enable-input.sh scripts/setup-voice-linux.sh scripts/test_runner.sh \
		scripts/verify_linux_bengali_shaping.sh \
		packaging/linux/AppRun packaging/linux/shadhin.install packaging/linux/PKGBUILD \
		packaging/linux/tarball-install.sh packaging/linux/tarball-uninstall.sh \
		platforms/macos-imk/scripts/build-macos-universal.sh platforms/macos-imk/scripts/package-macos-pkg.sh \
		.githooks/pre-commit .githooks/pre-push; \
	if command -v shellcheck >/dev/null 2>&1; then \
		shellcheck -S warning scripts/install-linux.sh scripts/shadhin-enable-input.sh scripts/setup-voice-linux.sh scripts/test_runner.sh \
			scripts/verify_linux_bengali_shaping.sh \
			packaging/linux/AppRun packaging/linux/tarball-install.sh packaging/linux/tarball-uninstall.sh \
			platforms/macos-imk/scripts/build-macos-universal.sh platforms/macos-imk/scripts/package-macos-pkg.sh \
			.githooks/pre-commit .githooks/pre-push; \
	fi; \
	$(PYTHON) -c 'import xml.etree.ElementTree as ET; ET.parse("platforms/linux-ibus/data/shadhin.xml"); ET.parse("packaging/linux/99-shadhin-bengali.conf")'; \
	if command -v xmllint >/dev/null 2>&1; then \
		fonts_dtd=""; \
		for cand in /usr/share/xml/fontconfig/fonts.dtd /etc/fonts/fonts.dtd; do \
			if [ -f "$$cand" ]; then fonts_dtd="$$cand"; break; fi; \
		done; \
		if [ -n "$$fonts_dtd" ]; then \
			xmllint --noout --nonet --dtdvalid "$$fonts_dtd" packaging/linux/99-shadhin-bengali.conf; \
		else \
			xmllint --noout --nonet packaging/linux/99-shadhin-bengali.conf; \
		fi; \
	fi; \
	if command -v desktop-file-validate >/dev/null 2>&1; then \
		tmp_desktop="$$(mktemp /tmp/shadhin-validate-XXXXXX.desktop)"; \
		printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=shadhin\nIcon=shadhin\nTerminal=false\nCategories=Utility;\nStartupWMClass=shadhin\n' > "$$tmp_desktop"; \
		desktop-file-validate "$$tmp_desktop"; \
		rm -f "$$tmp_desktop"; \
	fi; \
	if command -v rpmspec >/dev/null 2>&1; then \
		rpmspec -P packaging/linux/shadhin.spec >/dev/null; \
	fi; \
	$(call log_ok,Linux packaging manifests and scripts validated cleanly)

.PHONY: packages
packages: dist appdir arch-pkg ## Build all available Linux distro packages on this host (.tar.gz, AppDir, PKGBUILD, .deb, .rpm, .AppImage)
	$(Q)if command -v dpkg-deb >/dev/null 2>&1; then $(MAKE) deb PROFILE=$(PROFILE) V=$(V); fi
	$(Q)if command -v $(RPMBUILD) >/dev/null 2>&1; then $(MAKE) rpm PROFILE=$(PROFILE) V=$(V); fi
	$(Q)if command -v $(APPIMAGETOOL) >/dev/null 2>&1 || [ -n "$(APPIMAGE_RUNTIME)" ]; then $(MAKE) appimage PROFILE=$(PROFILE) V=$(V); fi
	$(Q)$(call log_ok,Available Linux packages staged in $(DIST_DIR))

.PHONY: exe
exe: ## Build Windows release binaries, FST dict & Inno Setup installer ($(WIN_SETUP_EXE))
	$(Q)if [ "$(HOST_OS)" != "Windows" ]; then \
		$(call log_warn,Windows installer (.exe) requires a Windows host with MSVC + Inno Setup 6); \
		exit 1; \
	fi
	$(Q)iscc_bin="$(ISCC)"; \
	if [ -z "$$iscc_bin" ]; then \
		if command -v ISCC.exe >/dev/null 2>&1; then \
			iscc_bin="$$(command -v ISCC.exe)"; \
		elif command -v iscc >/dev/null 2>&1; then \
			iscc_bin="$$(command -v iscc)"; \
		else \
			for cand in \
				"/c/Program Files (x86)/Inno Setup 6/ISCC.exe" \
				"/c/Program Files/Inno Setup 6/ISCC.exe" \
				"$${LOCALAPPDATA:-}/Programs/Inno Setup 6/ISCC.exe" \
				"C:/Program Files (x86)/Inno Setup 6/ISCC.exe" \
				"C:/Program Files/Inno Setup 6/ISCC.exe"; do \
				if [ -n "$$cand" ] && [ -f "$$cand" ]; then \
					iscc_bin="$$cand"; \
					break; \
				fi; \
			done; \
		fi; \
	fi; \
	if [ -z "$$iscc_bin" ] || ( ! [ -f "$$iscc_bin" ] && ! command -v "$$iscc_bin" >/dev/null 2>&1 ); then \
		$(call log_warn,Inno Setup 6 (ISCC.exe) not found -> install with: winget install JRSoftware.InnoSetup); \
		exit 1; \
	fi; \
	win_ver="$$(printf '%s' "$(PROJECT_VERSION)" | tr -d '\r')"; \
	$(call log_step,Building Windows release binaries ($(WIN_TARGET))...); \
	$(CARGO) build --release $(CARGO_V) $(CARGO_FLAGS) \
		-p bangla-windows-tsf -p bangla-gui -p bangla-voice -p bangla-dict-builder \
		--target $(WIN_TARGET); \
	$(call log_step,Compiling FST dictionary $(DICT_INPUT) -> target/bn_seed.fst...); \
	mkdir -p target "$(DIST_DIR)"; \
	"target/$(WIN_TARGET)/release/bangla-dict-builder.exe" --input "$(DICT_INPUT)" --output "target/bn_seed.fst"; \
	$(call log_step,Packaging Inno Setup installer -> $(WIN_SETUP_EXE)...); \
	SHADHIN_VERSION="$$win_ver" "$$iscc_bin" "$(WIN_ISS)"; \
	if command -v sha256sum >/dev/null 2>&1; then \
		(cd "$(DIST_DIR)" && sha256sum "shadhin-windows-x64-setup.exe" > "shadhin-windows-x64-setup.exe.sha256"); \
	fi; \
	$(call log_ok,Created $(WIN_SETUP_EXE))

.PHONY: docs-sync
docs-sync: ## Regenerate README.md, README.bn.md AUTO blocks and data/assets/*.svg from source catalogs
	$(Q)$(PYTHON) scripts/sync_readme.py --write

.PHONY: docs-check
docs-check: ## Verify README.md, README.bn.md, SVG assets, anchors, and source-catalog parity
	$(Q)$(PYTHON) scripts/sync_readme.py --check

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
