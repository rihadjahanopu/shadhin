#!/usr/bin/env bash
# Shadhin — Ordered 7-Gate Verification Dashboard (Unix: Linux / macOS)
set -uo pipefail

if [[ -t 1 ]]; then
  C_RESET=$'\033[0m'
  C_BOLD=$'\033[1m'
  C_DIM=$'\033[2m'
  C_RED=$'\033[1;31m'
  C_GREEN=$'\033[1;32m'
  C_BLUE=$'\033[1;34m'
  C_CYAN=$'\033[1;36m'
else
  C_RESET='' C_BOLD='' C_DIM='' C_RED='' C_GREEN='' C_BLUE='' C_CYAN=''
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT" || exit 1

now_ms() {
  python3 -c 'import time; print(int(time.perf_counter() * 1000))' 2>/dev/null || echo 0
}

declare -a STEP_NAMES=()
declare -a STEP_STATUS=()
declare -a STEP_TIMES=()
TOTAL_START_MS="$(now_ms)"
FAILED_ANY=0

run_gate() {
  local num="$1"
  local name="$2"
  shift 2

  printf '%s◆ [%s/7]%s %s%s%s ...\n' "$C_BLUE$C_BOLD" "$num" "$C_RESET" "$C_BOLD" "$name" "$C_RESET"
  local t0 t1 dt_ms dt_sec out rc=0
  t0="$(now_ms)"
  out="$("$@" 2>&1)" || rc=$?
  t1="$(now_ms)"
  dt_ms=$((t1 - t0))
  dt_sec="$(awk -v ms="$dt_ms" 'BEGIN { printf "%.2fs", ms/1000 }')"

  STEP_NAMES+=("$name")
  STEP_TIMES+=("$dt_sec")

  if (( rc == 0 )); then
    printf '  %s✔ PASSED%s %s(%s)%s\n\n' "$C_GREEN" "$C_RESET" "$C_DIM" "$dt_sec" "$C_RESET"
    STEP_STATUS+=("PASSED")
  else
    printf '  %s✖ FAILED%s %s(%s, exit %s)%s\n' "$C_RED" "$C_RESET" "$C_DIM" "$dt_sec" "$rc" "$C_RESET"
    printf '%s\n' "$out" | tail -n 30 >&2
    printf '\n'
    STEP_STATUS+=("FAILED")
    FAILED_ANY=1
  fi
}

gate_security() {
  make safety-audit
  make ffi-header-check
  make license-audit
  if command -v cargo-audit >/dev/null 2>&1; then
    cargo audit --no-fetch --deny warnings 2>/dev/null || cargo audit --deny warnings
  fi
}

gate_doc_and_scripts() {
  RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
  make desktop-validate
}

gate_benches() {
  cargo bench -p bangla-core -p bangla-voice -- --test
  python3 scripts/run_benchmarks.py --quick
}

printf '%sShadhin — Verification Dashboard%s\n\n' "$C_CYAN$C_BOLD" "$C_RESET"

run_gate 1 "Rustfmt Format Check" cargo fmt --all -- --check
run_gate 2 "Clippy (-D warnings) & Cross-Check" make lint
run_gate 3 "Safety, FFI Parity, License & CVE Audit" gate_security
run_gate 4 "Workspace Tests, C-ABI Smoke & Fcitx5 C++" bash -c 'make test && make test-fcitx5'
run_gate 5 "Voice Anti-Hallucination Benchmark" make voice-bench
run_gate 6 "Strict Docs & Packaging/ShellCheck" gate_doc_and_scripts
run_gate 7 "Criterion Benches & RSS/Latency Harness" gate_benches

TOTAL_END_MS="$(now_ms)"
TOTAL_SEC="$(awk -v ms="$((TOTAL_END_MS - TOTAL_START_MS))" 'BEGIN { printf "%.2fs", ms/1000 }')"

printf '%sSummary (%s total)%s\n' "$C_BOLD" "$TOTAL_SEC" "$C_RESET"
for idx in "${!STEP_NAMES[@]}"; do
  printf '  %-44s  %-8s  %s\n' "${STEP_NAMES[$idx]}" "${STEP_STATUS[$idx]}" "${STEP_TIMES[$idx]}"
done

exit "$FAILED_ANY"
