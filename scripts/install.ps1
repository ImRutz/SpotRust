<#
.SYNOPSIS
    All-in-one installer: installs Spotrust, makes sure the Spotify desktop client is
    installed, patches it, and verifies the result.

.DESCRIPTION
    One-line install (PowerShell):

        irm https://github.com/ImRutz/Spotrust/releases/latest/download/install.ps1 | iex

    What it does:
      1. downloads spotrust.exe from the GHCR OCI package (or a pinned version),
      2. checks that the downloaded binary actually runs,
      3. installs it to %LOCALAPPDATA%\Programs\Spotrust,
      4. adds that folder to your user PATH (and the current session),
      5. makes sure a patchable Spotify desktop client is installed:
           - missing          -> downloads and silently installs Spotify 1.2.63.394,
           - modern split-layout client (1.2.64+, xpui-snapshot.js) -> kept as-is,
           - other classic build -> moved aside to %APPDATA%\Spotify.spotrust-old,
             replaced with 1.2.63.394, login data (Users, prefs) copied back,
      6. runs `spotrust patch -y` and verifies the patched archive and binaries,
      7. registers the Windows scheduled task "SpotrustAutoPatch" (every 15 min,
         plus a daily self-update check) so the client is re-patched whenever
         Spotify updates itself.

    Run as a file to pass options:

        .\install.ps1 -Version v0.2.0 -InstallDir "D:\Tools\Spotrust" -NoPath

        .\install.ps1 -NoSpotify      # install the CLI only, do not touch Spotify
        .\install.ps1 -NoPatch        # install/keep Spotify but do not patch it
        .\install.ps1 -NoAutoPatch    # do not register the auto-patch task

.PARAMETER Version
    Release tag to install (for example v0.2.0). Default: latest.

.PARAMETER InstallDir
    Destination folder. Default: %LOCALAPPDATA%\Programs\Spotrust.

.PARAMETER NoPath
    Do not add the install folder to the user PATH.

.PARAMETER NoSpotify
    Skip the Spotify client install/check and the patch step.

.PARAMETER NoPatch
    Make sure Spotify is installed/kept, but do not patch it.

.PARAMETER NoAutoPatch
    Do not register the SpotrustAutoPatch scheduled task.
#>
param(
    [string]$Version = "latest",
    [string]$InstallDir = $(if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA "Programs\Spotrust" } else { Join-Path $env:USERPROFILE ".spotrust\bin" }),
    [switch]$NoPath,
    [switch]$NoSpotify,
    [switch]$NoPatch,
    [switch]$NoAutoPatch
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch { }

# Newest classic single-bundle Spotify build the bundled patch definitions match.
# Keep these in sync with scripts\launcher.ps1.
$PINNED = "1.2.63.394"
$INSTALLER_URLS = @(
    "https://loadspot.amd64fox1.workers.dev/download/spotify_installer-1.2.63.394.g126b0d89-x64.exe",
    "https://download.scdn.co/SpotifySetup.exe"
)

function Get-SpotifyVersion {
    param([string]$Exe)
    if (-not (Test-Path -LiteralPath $Exe)) { return "" }
    try { return [string](Get-Item -LiteralPath $Exe).VersionInfo.ProductVersion } catch { return "" }
}

function Test-SplitSpa {
    param([string]$Path)
    # Modern clients (1.2.64+) ship xpui-snapshot.js instead of a single xpui.js.
    try {
        if (-not (Test-Path -LiteralPath $Path)) { return $false }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($Path)
        try {
            $names = @($zip.Entries | ForEach-Object { $_.FullName })
        } finally {
            $zip.Dispose()
        }
        return (($names -contains "xpui-snapshot.js") -and ($names -notcontains "xpui.js"))
    } catch {
        return $false
    }
}

function Test-SplitClient {
    param([string]$AppDir)
    # The live archive is split before Spotrust runs, and its backup keeps the
    # split shape after Spotrust has folded the live archive into classic names.
    if (Test-SplitSpa (Join-Path $AppDir "Apps\xpui.spa")) { return $true }
    return (Test-SplitSpa (Join-Path $AppDir "Apps\xpui.spa.spotrust.bak"))
}

function Save-GhcrAsset {
    param([string]$Ref, [string]$Asset, [string]$OutFile)
    # Pull a file layer straight from the public GHCR OCI package (no oras/docker needed).
    $repo = "imrutz/spotrust"
    $token = (Invoke-RestMethod -UseBasicParsing -Uri ("https://ghcr.io/token?service=ghcr.io&scope=repository:" + $repo + ":pull")).token
    $headers = @{ Authorization = "Bearer " + $token; Accept = "application/vnd.oci.image.manifest.v1+json, application/vnd.oci.image.index.v1+json, application/json" }
    $man = Invoke-RestMethod -UseBasicParsing -Uri ("https://ghcr.io/v2/" + $repo + "/manifests/" + $Ref) -Headers $headers
    if ($man.manifests) {
        $man = Invoke-RestMethod -UseBasicParsing -Uri ("https://ghcr.io/v2/" + $repo + "/manifests/" + $man.manifests[0].digest) -Headers $headers
    }
    $layer = @($man.layers) | Where-Object { $_.annotations.'org.opencontainers.image.title' -eq $Asset } | Select-Object -First 1
    if (-not $layer) { throw ("asset " + $Asset + " not found in ghcr.io/" + $repo + ":" + $Ref) }
    Invoke-WebRequest -UseBasicParsing -Uri ("https://ghcr.io/v2/" + $repo + "/blobs/" + $layer.digest) -Headers @{ Authorization = "Bearer " + $token } -OutFile $OutFile
}

function Stop-Spotify {
    Get-Process -Name "Spotify" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}

function Install-Spotify {
    param([string]$Spa)
    Write-Host ("  downloading the Spotify " + $PINNED + " installer...")
    $setup = Join-Path ([IO.Path]::GetTempPath()) "SpotifySetup.exe"
    $ok = $false
    foreach ($u in $INSTALLER_URLS) {
        try {
            # The mirror rejects the default PowerShell user agent; send a browser one.
            Invoke-WebRequest -UseBasicParsing -UserAgent "Mozilla/5.0" -Uri $u -OutFile $setup
            $ok = $true
            break
        } catch {
            Write-Host ("  download failed: " + $u)
        }
    }
    if (-not $ok) {
        throw "could not download the Spotify installer - check your connection and run the installer again."
    }
    # Start the installer without -Wait: it can outlive its child process, and we poll for xpui.spa instead.
    Start-Process -FilePath $setup -ArgumentList "/silent" | Out-Null
    for ($i = 0; $i -lt 150 -and -not (Test-Path -LiteralPath $Spa); $i++) { Start-Sleep -Seconds 2 }
    if (-not (Test-Path -LiteralPath $Spa)) {
        throw "Spotify installer finished but Apps\xpui.spa was not found - open Spotify once and run the installer again (or use -NoSpotify)."
    }
    Start-Sleep -Seconds 3
}

$repo = "ImRutz/Spotrust"
$asset = "spotrust.exe"
$ref = if ($Version -and ($Version -ne "latest")) { $Version.TrimStart("v") } else { "latest" }
$label = if ($ref -eq "latest") { "latest" } else { "v" + $ref }
$ghcr = "ghcr.io/imrutz/spotrust:" + $ref

Write-Host ""
Write-Host "  Spotrust installer (all-in-one)" -ForegroundColor Cyan
Write-Host "  --------------------------------"
Write-Host "  release : $label"
Write-Host "  source  : $ghcr ($asset)"

if (-not (Test-Path -LiteralPath $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}
$InstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
$target = Join-Path $InstallDir $asset
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("spotrust-" + [Guid]::NewGuid().ToString("N") + ".exe")

Write-Host "  download: " -NoNewline
try {
    Save-GhcrAsset -Ref $ref -Asset $asset -OutFile $tmp
} catch {
    $ghcrError = $_.Exception.Message
    $fallback = if ($ref -eq "latest") { "https://github.com/$repo/releases/latest/download/$asset" } else { "https://github.com/$repo/releases/download/v$ref/$asset" }
    try {
        Invoke-WebRequest -Uri $fallback -OutFile $tmp -UseBasicParsing
    } catch {
        throw "Could not download $asset from $ghcr ($ghcrError) or $fallback - $($_.Exception.Message)"
    }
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

# Spotify desktop client: install it when missing, or replace a classic build the patches do not match.
if (-not $NoSpotify) {
    Write-Host ""
    Write-Host "  Spotify client" -ForegroundColor Cyan
    Write-Host "  --------------"
    $spApp = Join-Path $env:APPDATA "Spotify"
    $spExe = Join-Path $spApp "Spotify.exe"
    $spa = Join-Path $spApp "Apps\xpui.spa"
    $old = Join-Path $env:APPDATA "Spotify.spotrust-old"

    $version = Get-SpotifyVersion $spExe
    if (-not (Test-Path -LiteralPath $spa)) {
        Write-Host "  Spotify desktop not found - installing it..."
        Install-Spotify -Spa $spa
        Write-Host "  Spotify $PINNED installed."
    } elseif ($version -ne $PINNED -and -not (Test-SplitClient $spApp)) {
        $shown = if ($version) { $version } else { "unknown version" }
        Write-Host ("  Spotify " + $shown + " is installed, but Spotrust patches " + $PINNED + ".")
        Write-Host ("  Reinstalling Spotify " + $PINNED + " cleanly (your login data is kept)...")
        Stop-Spotify
        # Move the old client aside instead of patching on top of files from another build:
        # mixing Spotify 1.3.x files with the 1.2.63.394 binary makes the client crash.
        if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $spApp) { Move-Item -LiteralPath $spApp -Destination $old }
        Install-Spotify -Spa $spa
        if (Test-Path -LiteralPath (Join-Path $old "Users")) {
            Copy-Item -LiteralPath (Join-Path $old "Users") -Destination (Join-Path $spApp "Users") -Recurse -Force
        }
        if (Test-Path -LiteralPath (Join-Path $old "prefs")) {
            Copy-Item -LiteralPath (Join-Path $old "prefs") -Destination (Join-Path $spApp "prefs") -Force
        }
        Write-Host "  Spotify $PINNED installed (login data kept)."
    } elseif ((Test-SplitClient $spApp) -and ($version -ne $PINNED)) {
        $shown = if ($version) { $version } else { "unknown version" }
        Write-Host ("  Spotify " + $shown + " (modern split-layout build) found - keeping it.")
    } else {
        Write-Host "  Spotify $PINNED found."
    }

    if (-not $NoPatch) {
        Write-Host ""
        Write-Host "  Patch" -ForegroundColor Cyan
        Write-Host "  -----"
        & $target --path $spApp patch -y
        if ($LASTEXITCODE -ne 0) {
            throw "spotrust patch failed (exit code $LASTEXITCODE)."
        }
        if (-not $NoAutoPatch) {
            Write-Host ""
            Write-Host "  Auto-patch" -ForegroundColor Cyan
            Write-Host "  ----------"
            & $target --path $spApp autopatch --install
            if ($LASTEXITCODE -eq 0) {
                Write-Host "  Task 'SpotrustAutoPatch' re-patches Spotify after client updates and self-updates Spotrust daily."
            } else {
                Write-Host "  Warning: could not register the auto-patch task (you can run 'spotrust autopatch --install' later)."
            }
        }
    }
}

Write-Host ""
if ($NoSpotify) {
    Write-Host "  Done. Spotrust is installed. Run:" -ForegroundColor Green
    Write-Host "    spotrust patch      # back up, patch and verify your Spotify client"
} elseif ($NoPatch) {
    Write-Host "  Done. Spotrust is installed and Spotify is ready. Run:" -ForegroundColor Green
    Write-Host "    spotrust patch      # back up, patch and verify your Spotify client"
} else {
    Write-Host "  Done. Spotrust is installed and Spotify is patched. Start Spotify to use it." -ForegroundColor Green
}
Write-Host "    spotrust status     # check your Spotify install"
Write-Host "    spotrust verify     # verify the patched archive and binaries"
Write-Host "    spotrust restore    # put the original files back"
Write-Host ""
