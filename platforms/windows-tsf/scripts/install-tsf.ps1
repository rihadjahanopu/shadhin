<#
.SYNOPSIS
    Zero-setup Windows installer helper:
    1) Grants UWP/AppContainer ACLs and registers bangla_windows_tsf.dll (unless -UserActivationOnly)
    2) Enables & activates bn-BD TSF keyboard profile via input.dll (InstallLayoutOrTip + SetDefaultLayoutOrTip)
    3) Seeds %LOCALAPPDATA%\BanglaIME\config.ini (F12 toggle enabled, starts in English pass-through)
    4) Registers per-user startup & starts bangla-gui.exe tray companion if present
#>
param(
    [string]$DllPath = "$PSScriptRoot\..\..\..\target\release\bangla_windows_tsf.dll",
    [switch]$UserActivationOnly,
    [switch]$SkipGuiLaunch
)

$ErrorActionPreference = "Stop"

$ConfigDir = Join-Path $env:LOCALAPPDATA "BanglaIME"
if (-not (Test-Path $ConfigDir)) {
    New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null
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

    Write-Host "Registering Bangla TSF COM server via regsvr32.exe..."
    $proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/s `"$ResolvedDll`"" -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "regsvr32.exe failed with exit code $($proc.ExitCode)"
    }
}

# Activate Bangla IME profile for the current interactive desktop user without opening Control Panel.
$TipId = "0845:{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}{A3B7E841-6D4B-4E91-9A2D-5F1B0C8D4E11}"
$NativeCode = @'
using System;
using System.Runtime.InteropServices;

public static class BanglaInputSetup {
    [DllImport("input.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool InstallLayoutOrTip(string psz, uint dwFlags);

    [DllImport("input.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern bool SetDefaultLayoutOrTip(string psz, uint dwFlags);
}
'@
try {
    Add-Type -TypeDefinition $NativeCode -ErrorAction SilentlyContinue | Out-Null
    [void][BanglaInputSetup]::InstallLayoutOrTip($TipId, 0)
    [void][BanglaInputSetup]::SetDefaultLayoutOrTip($TipId, 0)
    Write-Host "Activated Bangla TSF profile ($TipId) for the current Windows user."
} catch {
    Write-Warning "Could not call input.dll InstallLayoutOrTip: $_"
}

$ConfigPath = Join-Path $ConfigDir "config.ini"
if (-not (Test-Path $ConfigPath)) {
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

$GuiCandidates = @(
    (Join-Path $PSScriptRoot "bangla-gui.exe"),
    (Join-Path (Split-Path -Parent $DllPath) "bangla-gui.exe")
)
$GuiExe = $GuiCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if ($GuiExe) {
    $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    if (-not (Test-Path $RunKey)) {
        New-Item -Path $RunKey -Force | Out-Null
    }
    Set-ItemProperty -Path $RunKey -Name "BanglaIME" -Value "`"$GuiExe`""
    if (-not $SkipGuiLaunch) {
        Start-Process -FilePath $GuiExe | Out-Null
    }
}

Write-Host "Bangla IME is ready. Press F12 in any app to switch between English and বাংলা."
