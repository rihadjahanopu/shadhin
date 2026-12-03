<#
.SYNOPSIS
    Applies SHA-256 Authenticode signature to bangla_windows_tsf.dll using signtool.exe.
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$DllPath,

    [Parameter(Mandatory = $true)]
    [string]$CertThumbprint,

    [string]$TimestampServer = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
$ResolvedDll = (Resolve-Path $DllPath).Path

$SignTool = Get-Command "signtool.exe" -ErrorAction SilentlyContinue
if (-not $SignTool) {
    throw "signtool.exe not found in PATH. Install Windows 10/11 SDK Signing Tools."
}

& $SignTool.Source sign /v /fd SHA256 /sha1 $CertThumbprint /tr $TimestampServer /td SHA256 $ResolvedDll
if ($LASTEXITCODE -ne 0) {
    throw "signtool.exe exited with code $LASTEXITCODE"
}

& $SignTool.Source verify /pa /v $ResolvedDll
if ($LASTEXITCODE -ne 0) {
    throw "Authenticode signature verification failed"
}
