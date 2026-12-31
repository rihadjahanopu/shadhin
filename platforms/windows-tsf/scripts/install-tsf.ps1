<#
.SYNOPSIS
    Zero-setup Windows installer helper for Shadhin:
    1) Grants UWP/AppContainer ACLs on install dir & %LOCALAPPDATA%\Shadhin (including \voice)
    2) Registers bangla_windows_tsf.dll COM server (unless -UserActivationOnly)
    3) Enables & immediately switches the active session to Shadhin (bn-BD) TSF profile (unless -SkipUserActivation)
    4) Migrates any legacy %LOCALAPPDATA%\BanglaIME config and seeds %LOCALAPPDATA%\Shadhin\settings.ini
    5) Registers per-user startup & starts a single shadhin.exe --tray companion if present
#>
param(
    [string]$DllPath = "$PSScriptRoot\..\..\..\target\release\bangla_windows_tsf.dll",
    [switch]$UserActivationOnly,
    [switch]$SkipConfigAcl,
    [switch]$SkipUserActivation,
    [switch]$SkipGuiLaunch,
    [switch]$SkipRunKey,
    [ValidateSet("RespectConfig", "Enable", "Disable")]
    [string]$AutostartMode = "RespectConfig",
    [switch]$Doctor
)

$ErrorActionPreference = "Stop"

$ConfigDir = Join-Path $env:LOCALAPPDATA "Shadhin"
$VoiceIpcDir = Join-Path $ConfigDir "voice"
$LegacyConfigDir = Join-Path $env:LOCALAPPDATA "BanglaIME"
$LogPath = Join-Path $ConfigDir "install.log"
$TipId = "0845:{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}{A3B7E841-6D4B-4E91-9A2D-5F1B0C8D4E11}"

function Write-InstallLog {
    param([string]$Message)
    $stamp = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss")
    try {
        Add-Content -Path $LogPath -Value "[$stamp] $Message" -Encoding UTF8 -ErrorAction SilentlyContinue
    } catch {
        # Best-effort diagnostic log only.
        Write-Verbose "Failed to append install log: $($_.Exception.Message)"
    }
}

function Invoke-IcaclsCommand {
    param(
        [string[]]$Arguments,
        [switch]$ShowOutput
    )
    $out = & icacls @Arguments 2>&1
    $code = $LASTEXITCODE
    if ($ShowOutput) {
        $out | Out-Host
    }
    if ($code -ne 0) {
        $msg = "icacls $($Arguments -join ' ') failed (exit $code): $($out -join ' ')"
        Write-InstallLog $msg
        Write-Warning $msg
        return $false
    }
    Write-InstallLog "icacls $($Arguments -join ' ') succeeded"
    return $true
}

function Test-DllHasExport {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$ExportName
    )
    try {
        $bytes = [System.IO.File]::ReadAllBytes($Path)
        if ($bytes.Length -lt 64) { return $false }
        $pe = [BitConverter]::ToInt32($bytes, 0x3C)
        if ($pe -le 0 -or ($pe + 24) -ge $bytes.Length) { return $false }
        if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x00004550) { return $false }
        $numSec = [BitConverter]::ToUInt16($bytes, $pe + 6)
        $optSize = [BitConverter]::ToUInt16($bytes, $pe + 20)
        $optOff = $pe + 24
        if (($optOff + $optSize) -gt $bytes.Length) { return $false }
        $magic = [BitConverter]::ToUInt16($bytes, $optOff)
        $expDirOff = if ($magic -eq 0x20B) { $optOff + 112 } elseif ($magic -eq 0x10B) { $optOff + 96 } else { return $false }
        if (($expDirOff + 8) -gt $bytes.Length) { return $false }
        $expRva = [BitConverter]::ToUInt32($bytes, $expDirOff)
        if ($expRva -eq 0) { return $false }
        $secStart = $optOff + $optSize
        $rvaToOff = {
            param([uint32]$rva)
            for ($i = 0; $i -lt $numSec; $i++) {
                $s = $secStart + ($i * 40)
                if (($s + 40) -gt $bytes.Length) { return -1 }
                $vs = [BitConverter]::ToUInt32($bytes, $s + 8)
                $va = [BitConverter]::ToUInt32($bytes, $s + 12)
                $rs = [BitConverter]::ToUInt32($bytes, $s + 16)
                $raw = [BitConverter]::ToUInt32($bytes, $s + 20)
                $span = [Math]::Max($vs, $rs)
                if ($rva -ge $va -and $rva -lt ($va + $span)) {
                    $off = [int64]($rva - $va) + [int64]$raw
                    if ($off -ge 0 -and $off -lt $bytes.Length) { return [int]$off }
                }
            }
            return -1
        }
        $expOff = & $rvaToOff $expRva
        if ($expOff -lt 0 -or ($expOff + 40) -gt $bytes.Length) { return $false }
        $numNames = [BitConverter]::ToUInt32($bytes, $expOff + 24)
        $namesRva = [BitConverter]::ToUInt32($bytes, $expOff + 32)
        $namesOff = & $rvaToOff $namesRva
        if ($namesOff -lt 0 -or ($namesOff + ($numNames * 4)) -gt $bytes.Length) { return $false }
        for ($i = 0; $i -lt $numNames; $i++) {
            $nRva = [BitConverter]::ToUInt32($bytes, $namesOff + ($i * 4))
            $nOff = & $rvaToOff $nRva
            if ($nOff -lt 0) { continue }
            $end = $nOff
            while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
            if ([System.Text.Encoding]::ASCII.GetString($bytes, $nOff, $end - $nOff) -eq $ExportName) {
                return $true
            }
        }
        return $false
    } catch {
        return $false
    }
}

if ($Doctor) {
    $Avx2Code = @'
using System;
using System.Runtime.InteropServices;
public static class ShadhinCpuProbe {
    [DllImport("kernel32.dll")]
    public static extern bool IsProcessorFeaturePresent(uint ProcessorFeature);
}
'@
    Add-Type -TypeDefinition $Avx2Code -ErrorAction SilentlyContinue | Out-Null
    $hasAvx2 = $false
    try { $hasAvx2 = [ShadhinCpuProbe]::IsProcessorFeaturePresent(40) } catch { $hasAvx2 = $false }
    $clsidExists = (Test-Path "Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Classes\CLSID\{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}") -or (Test-Path "Registry::HKEY_CLASSES_ROOT\CLSID\{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}")
    $override = (Get-ItemProperty "HKCU:\Control Panel\International\User Profile" -Name "InputMethodOverride" -ErrorAction SilentlyContinue).InputMethodOverride
    $report = [ordered]@{
        os = "windows"
        config_dir = $ConfigDir
        settings_ini_present = (Test-Path (Join-Path $ConfigDir "settings.ini"))
        dll_present = (Test-Path $DllPath)
        tsf_com_registered = $clsidExists
        input_method_override = $override
        avx2_supported = $hasAvx2
    }
    $report | ConvertTo-Json -Depth 4
    return
}

if (-not (Test-Path $ConfigDir)) {
    New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null
}
if (-not (Test-Path $VoiceIpcDir)) {
    New-Item -ItemType Directory -Path $VoiceIpcDir -Force | Out-Null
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

$ResolvedDll = $null
if (-not $UserActivationOnly) {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw "Administrator privileges are required to register the COM DLL and ACLs. Run PowerShell as Administrator or pass -UserActivationOnly."
    }

    $ResolvedDll = (Resolve-Path $DllPath).Path
    $DllDir = Split-Path -Parent $ResolvedDll

    Write-Host "Applying AppContainer read+execute ACLs on $DllDir and $ResolvedDll..."
    # S-1-15-2-1 = ALL APPLICATION PACKAGES (UWP / Edge / Store apps / Win11 Notepad)
    # S-1-16-4096 = Low Mandatory Level integrity label (AppContainer)
    [void](Invoke-IcaclsCommand -Arguments @($DllDir, "/grant", "*S-1-15-2-1:(OI)(CI)(RX)", "/T") -ShowOutput)
    [void](Invoke-IcaclsCommand -Arguments @($ResolvedDll, "/grant", "*S-1-15-2-1:(RX)") -ShowOutput)
    [void](Invoke-IcaclsCommand -Arguments @($ResolvedDll, "/setintegritylevel", "Low") -ShowOutput)
    if (-not $SkipConfigAcl) {
        [void](Invoke-IcaclsCommand -Arguments @($ConfigDir, "/grant", "*S-1-15-2-1:(OI)(CI)(RX)", "/T") -ShowOutput)
        [void](Invoke-IcaclsCommand -Arguments @($ConfigDir, "/setintegritylevel", "(OI)(CI)Low", "/T") -ShowOutput)
    }

    Write-Host "Registering Shadhin TSF COM server via regsvr32.exe..."
    $proc = Start-Process -FilePath "regsvr32.exe" -ArgumentList "/s `"$ResolvedDll`"" -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        Write-InstallLog "regsvr32.exe failed with exit code $($proc.ExitCode)"
        throw "regsvr32.exe failed with exit code $($proc.ExitCode)"
    }
    Write-InstallLog "regsvr32.exe registered $ResolvedDll"
} elseif (-not $SkipConfigAcl) {
    $okGrant = Invoke-IcaclsCommand -Arguments @($ConfigDir, "/grant", "*S-1-15-2-1:(OI)(CI)(RX)", "/T")
    $okLow = Invoke-IcaclsCommand -Arguments @($ConfigDir, "/setintegritylevel", "(OI)(CI)Low", "/T")
    if (-not ($okGrant -and $okLow)) {
        Write-Warning "Could not fully set AppContainer ACLs on $ConfigDir; see $LogPath."
    }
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
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText($ConfigPath, $DefaultIni, $utf8NoBom)
    }
}

$AutoActivateDisabled = $false
if (Test-Path $ConfigPath) {
    try {
        $iniRaw = Get-Content -Path $ConfigPath -ErrorAction SilentlyContinue
        if ($iniRaw -match '^\s*activation\.auto_activate\s*=\s*(false|0|no|off)\s*$') {
            $AutoActivateDisabled = $true
            Write-InstallLog "Respecting activation.auto_activate=false; skipping forced profile switch."
        }
    } catch {
        Write-Verbose "Could not inspect activation.auto_activate: $($_.Exception.Message)"
    }
}

# Activate and immediately switch the interactive user session to Shadhin (bn-BD).
if (-not $SkipUserActivation -and -not $AutoActivateDisabled) {
    # 1. Ensure bn-BD with Shadhin's TIP exists in the user language list without dropping existing languages.
    try {
        $langList = Get-WinUserLanguageList
        $bnEntry = $langList | Where-Object { $_.LanguageTag -eq "bn-BD" } | Select-Object -First 1
        $needsUpdate = $false
        if (-not $bnEntry) {
            $bnEntry = New-WinUserLanguageList "bn-BD" | Select-Object -First 1
            if ($bnEntry) {
                $bnEntry.InputMethodTips.Clear()
                $bnEntry.InputMethodTips.Add($TipId)
                $langList.Add($bnEntry)
                $needsUpdate = $true
            }
        } elseif (-not ($bnEntry.InputMethodTips | Where-Object { $_ -ieq $TipId })) {
            $bnEntry.InputMethodTips.Add($TipId)
            $needsUpdate = $true
        }
        if ($needsUpdate) {
            Set-WinUserLanguageList -LanguageList $langList -Force
            Write-InstallLog "Added $TipId to user language list"
        }
    } catch {
        Write-InstallLog "Get/Set-WinUserLanguageList note: $($_.Exception.Message)"
        Write-Warning "Could not update user language list: $($_.Exception.Message)"
    }

    # 2. Persist Shadhin as the Windows default input method override.
    try {
        Set-WinDefaultInputMethodOverride -InputTip $TipId
        Write-InstallLog "Set-WinDefaultInputMethodOverride -> $TipId"
    } catch {
        Write-InstallLog "Set-WinDefaultInputMethodOverride failed: $($_.Exception.Message)"
        Write-Warning "Could not set default input method override: $($_.Exception.Message)"
    }

    # 3. Call input.dll InstallLayoutOrTip + SetDefaultLayoutOrTip for compatibility.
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
        $installed = [ShadhinInputSetup]::InstallLayoutOrTip($TipId, 0)
        $setDef = [ShadhinInputSetup]::SetDefaultLayoutOrTip($TipId, 0)
        Write-InstallLog "input.dll InstallLayoutOrTip=$installed SetDefaultLayoutOrTip=$setDef"
        Write-Host "Activated Shadhin TSF profile ($TipId) for the current Windows user."
    } catch {
        Write-InstallLog "input.dll activation failed: $($_.Exception.Message)"
        Write-Warning "Could not call input.dll InstallLayoutOrTip: $_"
    }

    # 4. Invoke in-DLL ActivateShadhinProfile under the interactive user token so Windows switches immediately.
    $DllCandidates = @(
        $ResolvedDll,
        (Join-Path $PSScriptRoot "bangla_windows_tsf.dll"),
        $DllPath
    )
    $ActivationDll = $DllCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if ($ActivationDll) {
        try {
            $ResolvedActivationDll = (Resolve-Path $ActivationDll).Path
            if (Test-DllHasExport -Path $ResolvedActivationDll -ExportName "ActivateShadhinProfile") {
                $rd = Start-Process -FilePath "rundll32.exe" -ArgumentList "`"$ResolvedActivationDll`",ActivateShadhinProfile" -PassThru
                if (-not $rd.WaitForExit(10000)) {
                    try { $rd.Kill() } catch { Write-Verbose "Failed to terminate timed-out rundll32: $($_.Exception.Message)" }
                    Write-InstallLog "rundll32 ActivateShadhinProfile timed out"
                } else {
                    Write-InstallLog "rundll32 ActivateShadhinProfile exited $($rd.ExitCode)"
                }
            } else {
                Write-InstallLog "Skipped ActivateShadhinProfile: export missing in $ResolvedActivationDll (locked older DLL pending reboot)"
                Write-Warning "Skipping immediate session switch because $ResolvedActivationDll is an older locked copy pending reboot."
            }
        } catch {
            Write-InstallLog "rundll32 ActivateShadhinProfile failed: $($_.Exception.Message)"
            Write-Warning "Could not switch active session via rundll32: $($_.Exception.Message)"
        }
    } else {
        Write-InstallLog "Activation DLL not found; skipped ActivateShadhinProfile"
    }
}

$GuiCandidates = @(
    (Join-Path $PSScriptRoot "shadhin.exe"),
    (Join-Path (Split-Path -Parent $DllPath) "shadhin.exe")
)
$GuiExe = $GuiCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1

function Get-ConfiguredRunAtStartup {
    if (-not (Test-Path -LiteralPath $ConfigPath)) {
        return $true
    }
    try {
        $lines = Get-Content -Path $ConfigPath -ErrorAction SilentlyContinue
        if ($lines -match '^\s*run_at_startup\s*=\s*(false|0|no|off)\s*$') {
            return $false
        }
    } catch {
        Write-Verbose "Could not read run_at_startup: $($_.Exception.Message)"
    }
    return $true
}

function Set-ConfiguredRunAtStartup {
    [CmdletBinding(SupportsShouldProcess = $true)]
    param([Parameter(Mandatory = $true)][bool]$Enabled)
    $valStr = if ($Enabled) { "true" } else { "false" }
    if (-not $PSCmdlet.ShouldProcess($ConfigPath, "Set run_at_startup=$valStr")) {
        return
    }
    try {
        if (-not (Test-Path -LiteralPath $ConfigDir)) {
            New-Item -ItemType Directory -Path $ConfigDir -Force | Out-Null
        }
        $lines = if (Test-Path -LiteralPath $ConfigPath) {
            @(Get-Content -Path $ConfigPath -ErrorAction SilentlyContinue)
        } else {
            @()
        }
        $updated = $false
        $out = New-Object System.Collections.Generic.List[string]
        foreach ($line in $lines) {
            if ($line -match '^\s*run_at_startup\s*=') {
                $out.Add("run_at_startup=$valStr")
                $updated = $true
            } else {
                $out.Add($line)
            }
        }
        if (-not $updated) {
            $out.Add("run_at_startup=$valStr")
        }
        $tmpPath = "$ConfigPath.tmp.$PID"
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
        [System.IO.File]::WriteAllText($tmpPath, (($out -join "`n") + "`n"), $utf8NoBom)
        Move-Item -Path $tmpPath -Destination $ConfigPath -Force
        Write-InstallLog "Updated settings.ini run_at_startup=$valStr"
    } catch {
        Write-InstallLog "Failed updating run_at_startup=${valStr}: $($_.Exception.Message)"
    }
}

function Unregister-ShadhinAutostart {
    $TaskName = "Shadhin Tray"
    $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    try {
        $null = & schtasks.exe /Delete /TN $TaskName /F 2>&1
    } catch {
        Write-Verbose "Task delete note: $($_.Exception.Message)"
    }
    foreach ($val in @("BanglaIME", "Shadhin")) {
        Remove-ItemProperty -Path $RunKey -Name $val -ErrorAction SilentlyContinue
    }
    Write-InstallLog "Unregistered autostart (task '$TaskName' and HKCU Run entries)"
}

function Register-ShadhinFastAutostart {
    param([Parameter(Mandatory = $true)][string]$ExePath)
    $TaskName = "Shadhin Tray"
    $RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    $WorkDir = Split-Path -Parent $ExePath
    $Esc = { param([string]$s) [System.Security.SecurityElement]::Escape($s) }

    $UserCandidates = New-Object System.Collections.Generic.List[string]
    if ($env:USERDOMAIN -and $env:USERNAME) {
        $UserCandidates.Add("$($env:USERDOMAIN)\$($env:USERNAME)")
    }
    if ($env:USERNAME -and -not $UserCandidates.Contains($env:USERNAME)) {
        $UserCandidates.Add($env:USERNAME)
    }
    if ($UserCandidates.Count -eq 0) {
        $UserCandidates.Add("")
    }

    $TaskCreated = $false
    $MatchedUser = ""
    foreach ($UserId in $UserCandidates) {
        $UserXml = if ($UserId) { "      <UserId>$(& $Esc $UserId)</UserId>`r`n" } else { "" }
        $TaskXml = @"
<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Shadhin Bengali IME tray indicator immediately at logon with zero delay.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <Delay>PT0S</Delay>
$UserXml    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
$UserXml      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>$(& $Esc $ExePath)</Command>
      <Arguments>--tray</Arguments>
      <WorkingDirectory>$(& $Esc $WorkDir)</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"@
        $TmpXml = Join-Path ([System.IO.Path]::GetTempPath()) "shadhin-task-$PID.xml"
        try {
            [System.IO.File]::WriteAllText($TmpXml, $TaskXml, [System.Text.Encoding]::Unicode)
            $null = & schtasks.exe /Create /TN $TaskName /XML $TmpXml /F 2>&1
            if ($LASTEXITCODE -eq 0) {
                $TaskCreated = $true
                $MatchedUser = $UserId
                break
            }
        } catch {
            Write-InstallLog "Task Scheduler attempt for '$UserId' failed: $($_.Exception.Message)"
        } finally {
            Remove-Item -Path $TmpXml -Force -ErrorAction SilentlyContinue
        }
    }

    if (-not (Test-Path $RunKey)) {
        New-Item -Path $RunKey -Force | Out-Null
    }
    Remove-ItemProperty -Path $RunKey -Name "BanglaIME" -ErrorAction SilentlyContinue
    if ($TaskCreated) {
        # Remove legacy Run entry strictly AFTER Task Scheduler creation succeeds.
        Remove-ItemProperty -Path $RunKey -Name "Shadhin" -ErrorAction SilentlyContinue
        Write-InstallLog "Registered fast-lane Task Scheduler task '$TaskName' (user='$MatchedUser', AtLogOn, PT0S, Priority=5)"
    } else {
        # Fallback for locked-down / GPO environments where Task Scheduler denies creation.
        Set-ItemProperty -Path $RunKey -Name "Shadhin" -Value "`"$ExePath`" --tray"
        Write-InstallLog "Fell back to HKCU Run key for '$ExePath' --tray"
    }
}

if ($GuiExe) {
    if (-not $SkipRunKey) {
        if ($AutostartMode -eq "Enable") {
            Set-ConfiguredRunAtStartup -Enabled $true
            Register-ShadhinFastAutostart -ExePath $GuiExe
        } elseif ($AutostartMode -eq "Disable") {
            Set-ConfiguredRunAtStartup -Enabled $false
            Unregister-ShadhinAutostart
        } else {
            if (Get-ConfiguredRunAtStartup) {
                Register-ShadhinFastAutostart -ExePath $GuiExe
            } else {
                Unregister-ShadhinAutostart
            }
        }
    }
    if (-not $UserActivationOnly) {
        try {
            $UninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Shadhin"
            if (-not (Test-Path $UninstallKey)) { New-Item -Path $UninstallKey -Force | Out-Null }
            Set-ItemProperty -Path $UninstallKey -Name "DisplayName" -Value "Shadhin - Offline Bengali IME & Voice"
            Set-ItemProperty -Path $UninstallKey -Name "Publisher" -Value "Shadhin Contributors"
            Set-ItemProperty -Path $UninstallKey -Name "InstallLocation" -Value (Split-Path -Parent $GuiExe)
            Set-ItemProperty -Path $UninstallKey -Name "NoModify" -Value 1 -Type DWord
        } catch {
            Write-Verbose $_
        }
    }
    try {
        $BroadcastCode = @'
using System;
using System.Runtime.InteropServices;
public static class ShadhinEnvBroadcast {
    [DllImport("user32.dll", CharSet = CharSet.Auto, SetLastError = true)]
    public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
}
'@
        Add-Type -TypeDefinition $BroadcastCode -ErrorAction SilentlyContinue | Out-Null
        $res = [UIntPtr]::Zero
        [void][ShadhinEnvBroadcast]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, "Environment", 2, 2000, [ref]$res)
    } catch {
        Write-Verbose $_
    }
    if (-not $SkipGuiLaunch) {
        Start-Process -FilePath $GuiExe -ArgumentList "--tray" | Out-Null
    }
}
