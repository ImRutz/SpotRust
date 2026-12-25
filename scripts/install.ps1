<#
.SYNOPSIS
    Downloads and installs the Spotrust CLI (spotrust.exe) for Windows.

.DESCRIPTION
    One-line install (PowerShell):

        irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex

    What it does:
      1. downloads spotrust.exe from the latest GitHub release (or a pinned version),
      2. checks that the downloaded binary actually runs,
      3. installs it to %LOCALAPPDATA%\Programs\Spotrust,
      4. adds that folder to your user PATH (and the current session).

    Run as a file to pass options:

        .\install.ps1 -Version v0.2.0 -InstallDir "D:\Tools\Spotrust" -NoPath

.PARAMETER Version
    Release tag to install (for example v0.2.0). Default: latest.

.PARAMETER InstallDir
    Destination folder. Default: %LOCALAPPDATA%\Programs\Spotrust.

.PARAMETER NoPath
    Do not add the install folder to the user PATH.
#>
param(
    [string]$Version = "latest",
    [string]$InstallDir = $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA "Programs\Spotrust" } else { Join-Path $env:USERPROFILE ".spotrust\bin" }),
    [switch]$NoPath
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch { }

$repo = "ImRutz/Spotrust"
$asset = "spotrust.exe"

if ($Version -and ($Version -ne "latest")) {
    $tag = "v" + $Version.TrimStart("v")
    $url = "https://github.com/$repo/releases/download/$tag/$asset"
    $label = $tag
} else {
    $url = "https://github.com/$repo/releases/latest/download/$asset"
    $label = "latest"
}

Write-Host ""
Write-Host "  Spotrust installer" -ForegroundColor Cyan
Write-Host "  ------------------"
Write-Host "  release : $label"
Write-Host "  source  : $url"

if (-not (Test-Path -LiteralPath $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}
$InstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
$target = Join-Path $InstallDir $asset
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("spotrust-" + [Guid]::NewGuid().ToString("N") + ".exe")

Write-Host "  download: " -NoNewline
try {
    Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing
} catch {
    throw "Could not download $url - $($_.Exception.Message)"
}
$sizeMb = [Math]::Round((Get-Item -LiteralPath $tmp).Length / 1MB, 2)
Write-Host "ok ($sizeMb MB)"

# Make sure the download is a working Spotrust binary before touching an existing install.
$probe = & $tmp version 2>&1 | Out-String
if (($LASTEXITCODE -ne 0) -or ($probe -notmatch "spotrust")) {
    Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    throw "The downloaded file did not run as Spotrust: $($probe.Trim())"
}
Write-Host "  verify  : $((($probe.Trim() -split "`r?`n")[0]))"

Move-Item -LiteralPath $tmp -Destination $target -Force
Write-Host "  install : $target"

if (-not $NoPath) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $keep = @()
    if ($userPath) {
        $keep = @($userPath -split ";" | Where-Object { $_ -and ($_.TrimEnd("\").ToLowerInvariant() -ne $InstallDir.TrimEnd("\").ToLowerInvariant()) })
    }
    $newPath = (@($InstallDir) + $keep) -join ";"
    if ($newPath -ne $userPath) {
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    }
    if (-not (($env:Path -split ";") -contains $InstallDir)) {
        $env:Path = "$InstallDir;$env:Path"
    }
    Write-Host "  path    : added $InstallDir to your user PATH"
}

Write-Host ""
Write-Host "  Done. Open a new terminal and run:" -ForegroundColor Green
Write-Host "    spotrust status     # check your Spotify install"
Write-Host "    spotrust patch      # back up, patch and verify xpui.spa + Spotify.exe"
Write-Host "    spotrust restore    # put the original xpui.spa back"
Write-Host ""
