<#
.SYNOPSIS
    Shadhin — Ordered Verification Dashboard (Windows PowerShell)
#>
$ErrorActionPreference = "Stop"

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot
$Results = @()
$FailedAny = $false
$TotalSw = [Diagnostics.Stopwatch]::StartNew()

function Invoke-Gate {
    param(
        [int]$Num,
        [string]$Name,
        [scriptblock]$Action
    )
    Write-Host "[$Num/6] $Name ..." -ForegroundColor Cyan
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $status = "PASSED"
    try {
        & $Action
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) {
            throw "Command exited with code $LASTEXITCODE"
        }
        Write-Host ("  PASSED ({0:N2}s)`n" -f $sw.Elapsed.TotalSeconds) -ForegroundColor Green
    } catch {
        $status = "FAILED"
        $script:FailedAny = $true
        Write-Host ("  FAILED ({0:N2}s): {1}`n" -f $sw.Elapsed.TotalSeconds, $_) -ForegroundColor Red
    }
    $script:Results += [PSCustomObject]@{
        Gate   = $Name
        Status = $status
        Time   = ("{0:N2}s" -f $sw.Elapsed.TotalSeconds)
    }
}

try {
    Invoke-Gate 1 "Rustfmt Format Check" { cargo fmt --all -- --check }
    Invoke-Gate 2 "Clippy (-D warnings)" { cargo clippy --workspace --all-targets -- -D warnings }
    Invoke-Gate 3 "PowerShell AST & Safety Audits" {
        $psScripts = Get-ChildItem -Path platforms\windows-tsf\scripts,scripts -Filter *.ps1 -Recurse -ErrorAction SilentlyContinue
        foreach ($s in $psScripts) {
            $t = $null; $e = $null
            [void][System.Management.Automation.Language.Parser]::ParseFile($s.FullName, [ref]$t, [ref]$e)
            if ($e.Count -gt 0) { throw "Syntax error in $($s.FullName): $($e[0].Message)" }
        }
        cargo metadata --format-version=1 | python scripts\audit_licenses.py
    }
    Invoke-Gate 4 "Windows Core, Voice, TSF & GUI Tests" {
        cargo test -p bangla-core -p bangla-ffi -p bangla-voice -p bangla-windows-tsf -p bangla-gui-support -p bangla-gui --lib
    }
    Invoke-Gate 5 "Voice Eval Anti-Hallucination Benchmark" {
        cargo run -p bangla-voice --bin bangla_voice_cli -- eval
    }
    Invoke-Gate 6 "Strict Rustdoc Check" {
        $env:RUSTDOCFLAGS = "-D warnings"
        cargo doc --no-deps --workspace
    }
} finally {
    Pop-Location
}

Write-Host ("`nSummary ({0:N2}s total):" -f $TotalSw.Elapsed.TotalSeconds) -ForegroundColor White
$Results | Format-Table -AutoSize | Out-Host
if ($FailedAny) { exit 1 }
