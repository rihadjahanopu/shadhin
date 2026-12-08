#!/usr/bin/env python3
"""
scripts/run_benchmarks.py — Empirical latency & RSS benchmark harness for Shadhin.

Measures cold/warm CLI latency and peak resident memory (`ru_maxrss` via `os.wait4`)
in isolated temporary runtime directories, reporting min, p50, mean, p95, p99, max,
and resident memory footprint in JSON or human-readable summary form.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import statistics as st
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path
from typing import Any


REPO_ROOT = Path(__file__).resolve().parent.parent


def resolve_bin(name: str) -> str | None:
    """Finds a release or debug binary under target/."""
    exe = f"{name}.exe" if os.name == "nt" else name
    for profile in ("release", "debug"):
        candidate = REPO_ROOT / "target" / profile / exe
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return None


def percentile(sorted_vals: list[float], pct: float) -> float:
    """Linear-interpolated percentile (R-7) on a pre-sorted non-empty list."""
    if len(sorted_vals) == 1:
        return sorted_vals[0]
    pos = (pct / 100.0) * (len(sorted_vals) - 1)
    lo = int(pos)
    hi = min(lo + 1, len(sorted_vals) - 1)
    frac = pos - lo
    return sorted_vals[lo] + frac * (sorted_vals[hi] - sorted_vals[lo])


def summarize(samples: list[float], max_rss_kb: list[int]) -> dict[str, Any]:
    ordered = sorted(samples)
    rss_mb = [kb / 1024.0 for kb in max_rss_kb]
    return {
        "count": len(ordered),
        "min_ms": round(ordered[0], 3),
        "p50_ms": round(percentile(ordered, 50.0), 3),
        "mean_ms": round(st.mean(ordered), 3),
        "p95_ms": round(percentile(ordered, 95.0), 3),
        "p99_ms": round(percentile(ordered, 99.0), 3),
        "max_ms": round(ordered[-1], 3),
        "median_rss_mb": round(st.median(rss_mb), 2),
        "max_rss_mb": round(max(rss_mb), 2),
    }


def measure_cmd(cmd: list[str], iterations: int, warmup: int, env: dict[str, str]) -> dict[str, Any] | None:
    for _ in range(warmup):
        proc = sp.Popen(cmd, stdout=sp.DEVNULL, stderr=sp.DEVNULL, cwd=str(REPO_ROOT), env=env)
        if hasattr(os, "wait4"):
            os.wait4(proc.pid, 0)
        else:
            proc.wait()

    lat_ms: list[float] = []
    rss_kb: list[int] = []
    for _ in range(iterations):
        t0 = time.perf_counter_ns()
        proc = sp.Popen(cmd, stdout=sp.DEVNULL, stderr=sp.DEVNULL, cwd=str(REPO_ROOT), env=env)
        if hasattr(os, "wait4"):
            _, status, ru = os.wait4(proc.pid, 0)
            maxrss = int(getattr(ru, "ru_maxrss", 0))
            if sys.platform == "darwin":
                maxrss = maxrss // 1024
            rc = os.waitstatus_to_exitcode(status)
        else:
            rc = proc.wait()
            maxrss = 0
        t1 = time.perf_counter_ns()
        if rc != 0:
            return None
        lat_ms.append((t1 - t0) / 1e6)
        rss_kb.append(maxrss)
    return summarize(lat_ms, rss_kb)


def main() -> int:
    parser = argparse.ArgumentParser(description="Shadhin empirical benchmark suite")
    parser.add_argument("--quick", action="store_true", help="Run fast CI iteration counts")
    parser.add_argument("--json-out", type=Path, help="Optional JSON report output file")
    args = parser.parse_args()

    iters = 5 if args.quick else 20
    warmup = 1 if args.quick else 3
    report: dict[str, Any] = {
        "platform": platform.platform(),
        "benchmarks": {},
    }

    with tempfile.TemporaryDirectory(prefix="shadhin_bench_") as tmp:
        env = os.environ.copy()
        env["TMPDIR"] = tmp
        env["XDG_RUNTIME_DIR"] = tmp
        env["XDG_CONFIG_HOME"] = tmp

        voice_cli = resolve_bin("bangla_voice_cli")
        if voice_cli:
            if res := measure_cmd([voice_cli, "eval"], iters, warmup, env):
                report["benchmarks"]["voice_eval"] = res
            if res := measure_cmd([voice_cli, "doctor"], iters, warmup, env):
                report["benchmarks"]["voice_doctor"] = res

        dict_builder = resolve_bin("bangla-dict-builder")
        if dict_builder:
            out_fst = Path(tmp) / "bench_dict.fst"
            if res := measure_cmd(
                [dict_builder, "--input", "data/bn_words.tsv", "--output", str(out_fst)],
                1 if args.quick else 3,
                1,
                env,
            ):
                report["benchmarks"]["dict_fst_compile"] = res

        ffi_smoke = REPO_ROOT / "target" / "ffi_smoke"
        if ffi_smoke.is_file() and os.access(ffi_smoke, os.X_OK):
            if res := measure_cmd([str(ffi_smoke)], iters, warmup, env):
                report["benchmarks"]["ffi_smoke"] = res

    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
