#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Grants UWP/AppContainer read+execute ACLs and registers the Bangla TSF COM DLL.
#>
param(
    [string]$DllPath = "$PSScriptRoot\..\..\..\target\release\bangla_windows_tsf.dll"
)

$ErrorActionPreference = "Stop"
$ResolvedDll = (Resolve-Path $DllPath).Path
$DllDir = Split-Path -Parent $ResolvedDll

Write-Host "Applying AppContainer read+execute ACLs on $DllDir and $ResolvedDll..."
# S-1-15-2-1 = ALL APPLICATION PACKAGES (UWP / Edge / Store apps)
# S-1-16-4096 = Low Mandatory Level integrity label (AppContainer)
& icacls $DllDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T | Out-Host
& icacls $ResolvedDll /grant "*S-1-15-2-1:(RX)" | Out-Host
& icacls $ResolvedDll /setintegritylevel Low | Out-Host

$ConfigDir = Join-Path $env:LOCALAPPDATA "BanglaIME"
if (-not (Test-Path $ConfigDir)) {
    New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null
}
& icacls $ConfigDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T | Out-Host
& icacls $ConfigDir /setintegritylevel Low | Out-Host

Write-Host "Registering Bangla TSF COM server via regsvr32.exe..."
$proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/s `"$ResolvedDll`"" -Wait -PassThru
if ($proc.ExitCode -ne 0) {
    throw "regsvr32.exe failed with exit code $($proc.ExitCode)"
}

Write-Host "Bangla TSF registered successfully for bn-BD (0x0845) and bn-IN (0x0445)."
