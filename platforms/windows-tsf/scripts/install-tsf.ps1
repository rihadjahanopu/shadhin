<#
.SYNOPSIS
    Zero-setup Windows installer helper for Shadhin:
    1) Grants UWP/AppContainer ACLs and registers bangla_windows_tsf.dll (unless -UserActivationOnly)
    2) Enables & activates bn-BD TSF keyboard profile via input.dll (InstallLayoutOrTip + SetDefaultLayoutOrTip)
    3) Migrates any legacy %LOCALAPPDATA%\BanglaIME config and seeds %LOCALAPPDATA%\Shadhin\settings.ini
    4) Registers per-user startup & starts a single shadhin.exe --tray companion if present
#>
param(
    [string]$DllPath = "$PSScriptRoot\..\..\..\target\release\bangla_windows_tsf.dll",
    [switch]$UserActivationOnly,
    [switch]$SkipGuiLaunch,
    [switch]$SkipRunKey
)

$ErrorActionPreference = "Stop"

$ConfigDir = Join-Path $env:LOCALAPPDATA "Shadhin"
$LegacyConfigDir = Join-Path $env:LOCALAPPDATA "BanglaIME"
if (-not (Test-Path $ConfigDir)) {
    New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null
}
if (Test-Path $LegacyConfigDir) {
    foreach ($f in @("settings.ini", "config.ini", "autocorrect.tsv", "user_words.tsv")) {
        $src = Join-Path $LegacyConfigDir $f
        $dst = Join-Path $ConfigDir $f
        if ((Test-Path $src) -and (-not (Test-Path $dst))) {
            Copy-Item -Path $src -Destination $dst -ErrorAction SilentlyContinue
        }
    }
}

if (-not $UserActivationOnly) {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw "Administrator privileges are required to register the COM DLL and ACLs. Run PowerShell as Administrator or pass -UserActivationOnly."
    }

    $ResolvedDll = (Resolve-Path $DllPath).Path
    $DllDir = Split-Path -Parent $ResolvedDll

    Write-Host "Applying AppContainer read+execute ACLs on $DllDir and $ResolvedDll..."
    # S-1-15-2-1 = ALL APPLICATION PACKAGES (UWP / Edge / Store apps)
    # S-1-16-4096 = Low Mandatory Level integrity label (AppContainer)
    & icacls $DllDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T | Out-Host
    & icacls $ResolvedDll /grant "*S-1-15-2-1:(RX)" | Out-Host
    & icacls $ResolvedDll /setintegritylevel Low | Out-Host
    & icacls $ConfigDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T | Out-Host
    & icacls $ConfigDir /setintegritylevel Low | Out-Host

    Write-Host "Registering Shadhin TSF COM server via regsvr32.exe..."
    $proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/s `"$ResolvedDll`"" -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "regsvr32.exe failed with exit code $($proc.ExitCode)"
    }
} else {
    try {
        & icacls $ConfigDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T | Out-Null
        & icacls $ConfigDir /setintegritylevel Low | Out-Null
    } catch {
        # Best effort for AppContainer config visibility
    }
}

# Activate Shadhin TSF profile for the current interactive desktop user without opening Control Panel.
$TipId = "0845:{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}{A3B7E841-6D4B-4E91-9A2D-5F1B0C8D4E11}"
$NativeCode = @'
using System;
using System.Runtime.InteropServices;

public static class ShadhinInputSetup {
    [DllImport("input.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool InstallLayoutOrTip(string psz, uint dwFlags);

    [DllImport("input.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool SetDefaultLayoutOrTip(string psz, uint dwFlags);
}
'@
try {
    Add-Type -TypeDefinition $NativeCode -ErrorAction SilentlyContinue | Out-Null
    [void][ShadhinInputSetup]::InstallLayoutOrTip($TipId, 0)
    [void][ShadhinInputSetup]::SetDefaultLayoutOrTip($TipId, 0)
    Write-Host "Activated Shadhin TSF profile ($TipId) for the current Windows user."
} catch {
    Write-Warning "Could not call input.dll InstallLayoutOrTip: $_"
}

$ConfigPath = Join-Path $ConfigDir "settings.ini"
if (-not (Test-Path $ConfigPath)) {
    $LegacyIni = Join-Path $ConfigDir "config.ini"
    if (Test-Path $LegacyIni) {
        Copy-Item -Path $LegacyIni -Destination $ConfigPath -ErrorAction SilentlyContinue
    } else {
        $DefaultIni = @"
layout=phonetic
start_bangla_mode=false
enable_mode_hotkey=true
mode_hotkey=F12
cycle_layout_hotkey=Ctrl+Shift+L
enabled_phonetic=true
enabled_probhat=true
enabled_jatiya=true
run_at_startup=true
"@
        Set-Content -Path $ConfigPath -Value $DefaultIni -Encoding UTF8
    }
}

$GuiCandidates = @(
    (Join-Path $PSScriptRoot "shadhin.exe"),
    (Join-Path (Split-Path -Parent $DllPath) "shadhin.exe")
)
$GuiExe = $GuiCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if ($GuiExe) {
    if (-not $SkipRunKey) {
        $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
        if (-not (Test-Path $RunKey)) {
            New-Item -Path $RunKey -Force | Out-Null
        }
        Remove-ItemProperty -Path $RunKey -Name "BanglaIME" -ErrorAction SilentlyContinue
        Set-ItemProperty -Path $RunKey -Name "Shadhin" -Value "`"$GuiExe`" --tray"
    }
    if (-not $SkipGuiLaunch) {
        Start-Process -FilePath $GuiExe -ArgumentList "--tray" | Out-Null
    }
}
