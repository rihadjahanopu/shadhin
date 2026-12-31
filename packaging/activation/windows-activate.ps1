<#
.SYNOPSIS
    Unified Windows TSF activation, portable install, and diagnostic helper for Shadhin.
    Uses standard Windows Text Services Framework (COM in-process) with zero global hooks.
#>
param(
    [string]$InstallDir = $PSScriptRoot,
    [switch]$Install,
    [switch]$Register,
    [switch]$Activate,
    [switch]$Doctor,
    [switch]$Uninstall,
    [switch]$Silent
)

$ErrorActionPreference = "Stop"

$Clsid = "{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}"
$ProfileId = "{A3B7E841-6D4B-4E91-9A2D-5F1B0C8D4E11}"
$TipId = "0845:${Clsid}${ProfileId}"

$DllPath = Join-Path $InstallDir "bangla_windows_tsf.dll"
$GuiPath = Join-Path $InstallDir "shadhin.exe"
$VoicePath = Join-Path $InstallDir "bangla_voice_cli.exe"
$DictPath = Join-Path $InstallDir "bn_seed.fst"
$HelperPath = Join-Path $InstallDir "install-tsf.ps1"

function Write-Info {
    param([string]$Message)
    if (-not $Silent) {
        Write-Host $Message
    }
}

function Test-ShadhinState {
    Write-Info "== Shadhin Windows TSF Diagnostic =="
    $allOk = $true

    foreach ($item in @(
        @{ Name = "TSF COM DLL"; Path = $DllPath },
        @{ Name = "GUI / Tray"; Path = $GuiPath },
        @{ Name = "Voice CLI"; Path = $VoicePath },
        @{ Name = "FST Dict"; Path = $DictPath }
    )) {
        if (Test-Path -LiteralPath $item.Path) {
            Write-Info ("[OK]   {0}: {1}" -f $item.Name, $item.Path)
        } else {
            Write-Info ("[MISS] {0}: {1}" -f $item.Name, $item.Path)
            $allOk = $false
        }
    }

    $clsidKey = "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Classes\CLSID\$Clsid"
    if (Test-Path -LiteralPath $clsidKey) {
        Write-Info "[OK]   COM CLSID registered: $Clsid"
    } else {
        Write-Info "[MISS] COM CLSID not registered in HKLM: $Clsid"
        $allOk = $false
    }

    $override = (Get-ItemProperty -Path "HKCU:\Control Panel\International\User Profile" -Name "InputMethodOverride" -ErrorAction SilentlyContinue).InputMethodOverride
    if ($override -and ($override.ToLowerInvariant() -eq $TipId.ToLowerInvariant())) {
        Write-Info "[OK]   Default input method override is Shadhin ($TipId)"
    } else {
        Write-Info "[INFO] InputMethodOverride='$override' (expected '$TipId' for auto-selected bn-BD)"
    }

    $hasTip = $false
    try {
        $langs = Get-WinUserLanguageList
        foreach ($lang in $langs) {
            if ($lang.InputMethodTips -contains $TipId) {
                $hasTip = $true
                break
            }
        }
    } catch {
        Write-Info "[WARN] Could not query Get-WinUserLanguageList: $($_.Exception.Message)"
    }
    if ($hasTip) {
        Write-Info "[OK]   Shadhin tip enabled in Windows language list"
    } else {
        Write-Info "[INFO] Shadhin tip not yet listed in Get-WinUserLanguageList"
    }

    $null = & schtasks.exe /Query /TN "Shadhin Tray" 2>&1
    if ($LASTEXITCODE -eq 0) {
        Write-Info "[OK]   Autostart: Task Scheduler 'Shadhin Tray' (AtLogOn, PT0S, Priority=5)"
    } else {
        $runVal = (Get-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "Shadhin" -ErrorAction SilentlyContinue).Shadhin
        if ($runVal) {
            Write-Info "[INFO] Autostart: HKCU Run fallback ($runVal)"
        } else {
            Write-Info "[INFO] Autostart: disabled"
        }
    }

    if (Test-Path -LiteralPath $GuiPath) {
        try {
            $doc = & $GuiPath --doctor 2>&1 | Out-String
            if ($doc.Trim()) {
                Write-Info $doc.Trim()
            }
        } catch {
            Write-Info "[WARN] shadhin.exe --doctor failed: $($_.Exception.Message)"
        }
    }

    return $allOk
}

if ($Uninstall) {
    try {
        $null = & schtasks.exe /Delete /TN "Shadhin Tray" /F 2>&1
    } catch {
        Write-Info "[WARN] Could not remove 'Shadhin Tray' scheduled task: $($_.Exception.Message)"
    }
    foreach ($val in @("BanglaIME", "Shadhin")) {
        Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name $val -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $DllPath) {
        $proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList @("/s", "/u", "`"$DllPath`"") -Wait -PassThru -NoNewWindow
        Write-Info "Unregistered TSF DLL (exit $($proc.ExitCode))"
    }
    exit 0
}

if ($Install -or $Register) {
    if (-not (Test-Path -LiteralPath $DllPath)) {
        throw "Missing TSF DLL at $DllPath"
    }
    $null = & icacls.exe $InstallDir /grant "*S-1-15-2-1:(OI)(CI)(RX)" /T 2>&1
    $null = & icacls.exe $DllPath /setintegritylevel Low 2>&1
    $reg = Start-Process -FilePath "regsvr32.exe" -ArgumentList @("/s", "`"$DllPath`"") -Wait -PassThru -NoNewWindow
    if ($reg.ExitCode -ne 0) {
        throw "regsvr32 failed with exit code $($reg.ExitCode)"
    }
    Write-Info "Registered Shadhin TSF COM server: $DllPath"
}

if ($Install -or $Activate) {
    if (Test-Path -LiteralPath $HelperPath) {
        $argsList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $HelperPath, "-DllPath", $DllPath, "-UserActivationOnly")
        if ($Silent) {
            $argsList += @("-SkipGuiLaunch")
        }
        $act = Start-Process -FilePath "powershell.exe" -ArgumentList $argsList -Wait -PassThru -NoNewWindow
        if ($act.ExitCode -ne 0) {
            Write-Warning "Activation helper exited with code $($act.ExitCode)"
        }
    } elseif (Test-Path -LiteralPath $DllPath) {
        $null = Start-Process -FilePath "rundll32.exe" -ArgumentList "`"$DllPath`",ActivateShadhinProfile" -Wait -PassThru -NoNewWindow
    }
}

if ($Doctor -or (-not ($Install -or $Register -or $Activate -or $Uninstall))) {
    $ok = Test-ShadhinState
    if (-not $ok) {
        exit 1
    }
}
exit 0
