# SpotRust launcher - shared PowerShell logic behind Spotrust.bat, Spotrust_Auto.bat and Uninstall.bat.
#
# The .bat wrappers set these environment variables and then run this script:
#   REF          GHCR tag to fetch spotrust.exe from (default: latest)
#   URL          optional direct download URL override for spotrust.exe (e.g. file:// for tests)
#   DIR / EXE    install folder and path of spotrust.exe
#   CMD, PARAM   subcommand and flags passed to spotrust
#   GETSPOTIFY   1 = make sure a patchable Spotify build is installed before patching
#                    (missing -> install pinned 1.2.63.394; other classic build -> replace
#                    with pinned; modern split-layout client -> kept as-is)
#
# The launchers are generated from this file by tools/make_bats.py (the script is
# embedded in each .bat as a base64 -EncodedCommand, so the .bat stays standalone).
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

# Newest Spotify build the bundled patch definitions match (classic single-bundle UI).
$PINNED = '1.2.63.394'
$INSTALLER_URLS = @(
    'https://loadspot.amd64fox1.workers.dev/download/spotify_installer-1.2.63.394.g126b0d89-x64.exe',
    'https://download.scdn.co/SpotifySetup.exe'
)

$spApp = Join-Path $env:APPDATA 'Spotify'
$spExe = Join-Path $spApp 'Spotify.exe'
$spa = Join-Path $spApp 'Apps\xpui.spa'
$old = Join-Path $env:APPDATA 'Spotify.spotrust-old'

function Get-SpotifyVersion {
    if (-not (Test-Path -LiteralPath $spExe)) { return '' }
    try { return [string](Get-Item -LiteralPath $spExe).VersionInfo.ProductVersion } catch { return '' }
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
        return (($names -contains 'xpui-snapshot.js') -and ($names -notcontains 'xpui.js'))
    } catch {
        return $false
    }
}

function Test-SplitClient {
    # The live archive is split before SpotRust runs, and its backup keeps the
    # split shape after SpotRust has folded the live archive into classic names.
    if (Test-SplitSpa $spa) { return $true }
    $bak = Join-Path $spApp 'Apps\xpui.spa.spotrust.bak'
    return (Test-SplitSpa $bak)
}

function Save-GhcrAsset {
    param([string]$Ref, [string]$Asset, [string]$OutFile)
    # Pull a file layer straight from the public GHCR OCI package (no oras/docker needed).
    $repo = 'imrutz/spotrust'
    $token = (Invoke-RestMethod -UseBasicParsing -Uri ('https://ghcr.io/token?service=ghcr.io&scope=repository:' + $repo + ':pull')).token
    $headers = @{ Authorization = 'Bearer ' + $token; Accept = 'application/vnd.oci.image.manifest.v1+json, application/vnd.oci.image.index.v1+json, application/json' }
    $man = Invoke-RestMethod -UseBasicParsing -Uri ('https://ghcr.io/v2/' + $repo + '/manifests/' + $Ref) -Headers $headers
    if ($man.manifests) {
        $man = Invoke-RestMethod -UseBasicParsing -Uri ('https://ghcr.io/v2/' + $repo + '/manifests/' + $man.manifests[0].digest) -Headers $headers
    }
    $layer = @($man.layers) | Where-Object { $_.annotations.'org.opencontainers.image.title' -eq $Asset } | Select-Object -First 1
    if (-not $layer) { throw ('asset ' + $Asset + ' not found in ghcr.io/' + $repo + ':' + $Ref) }
    Invoke-WebRequest -UseBasicParsing -Uri ('https://ghcr.io/v2/' + $repo + '/blobs/' + $layer.digest) -Headers @{ Authorization = 'Bearer ' + $token } -OutFile $OutFile
}

function Stop-Spotify {
    Get-Process -Name 'Spotify' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}

function Install-Spotify {
    Write-Host ('  downloading the Spotify ' + $PINNED + ' installer...')
    $setup = Join-Path $env:TEMP 'SpotifySetup.exe'
    $ok = $false
    foreach ($u in $INSTALLER_URLS) {
        try {
            # The mirror rejects the default PowerShell user agent; send a browser one.
            Invoke-WebRequest -UseBasicParsing -UserAgent 'Mozilla/5.0' -Uri $u -OutFile $setup
            $ok = $true
            break
        } catch {
            Write-Host ('  download failed: ' + $u)
        }
    }
    if (-not $ok) {
        throw 'could not download the Spotify installer - check your connection and run this launcher again.'
    }
    # Start the installer without -Wait: it can outlive its child process, and we poll for xpui.spa instead.
    Start-Process -FilePath $setup -ArgumentList '/silent' | Out-Null
    for ($i = 0; $i -lt 150 -and -not (Test-Path -LiteralPath $spa); $i++) { Start-Sleep -Seconds 2 }
    if (-not (Test-Path -LiteralPath $spa)) {
        throw 'Spotify installer finished but Apps\xpui.spa was not found - open Spotify once and run this launcher again.'
    }
    Start-Sleep -Seconds 3
}

# 1. Always fetch the newest binary from GHCR (or the URL override) and replace the installed copy.
New-Item -ItemType Directory -Force -Path $env:DIR | Out-Null
$tmp = Join-Path $env:TEMP ('spotrust-launcher-' + [Guid]::NewGuid().ToString('N') + '.exe')
if ($env:URL) {
    Invoke-WebRequest -UseBasicParsing -Uri $env:URL -OutFile $tmp
} else {
    $ref = if ($env:REF) { $env:REF } else { 'latest' }
    try {
        Save-GhcrAsset -Ref $ref -Asset 'spotrust.exe' -OutFile $tmp
    } catch {
        Write-Host ('  GHCR download failed (' + $_.Exception.Message + '), trying GitHub release...')
        Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/ImRutz/SpotRust/releases/latest/download/spotrust.exe' -OutFile $tmp
    }
}
Move-Item -LiteralPath $tmp -Destination $env:EXE -Force
Write-Host ('  spotrust: ' + (Join-Path $env:DIR 'spotrust.exe') + ' (' + (& $env:EXE --version) + ')')

# 2. Spotify client: install it when missing, or replace a build the patches do not match.
if ($env:GETSPOTIFY -eq '1') {
    $version = Get-SpotifyVersion
    if (-not (Test-Path -LiteralPath $spa)) {
        Write-Host '  Spotify desktop not found - installing it...'
        Install-Spotify
        Write-Host '  Spotify installed.'
    } elseif ($version -ne $PINNED -and -not (Test-SplitClient)) {
        $shown = if ($version) { $version } else { 'unknown version' }
        Write-Host ('  Spotify ' + $shown + ' is installed, but SpotRust patches ' + $PINNED + '.')
        Write-Host ('  Reinstalling Spotify ' + $PINNED + ' cleanly (your login data is kept)...')
        Stop-Spotify
        # Move the old client aside instead of patching on top of files from another build:
        # mixing Spotify 1.3.x files with the 1.2.63.394 binary makes the client crash.
        if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $spApp) { Move-Item -LiteralPath $spApp -Destination $old }
        Install-Spotify
        if (Test-Path -LiteralPath (Join-Path $old 'Users')) {
            Copy-Item -LiteralPath (Join-Path $old 'Users') -Destination (Join-Path $spApp 'Users') -Recurse -Force
        }
        if (Test-Path -LiteralPath (Join-Path $old 'prefs')) {
            Copy-Item -LiteralPath (Join-Path $old 'prefs') -Destination (Join-Path $spApp 'prefs') -Force
        }
        Write-Host ('  Spotify ' + $PINNED + ' installed (login data kept).')
    }
}

# 2b. Restoring/uninstalling the client also removes the auto-patch task.
if ($env:CMD -eq 'restore') {
    & schtasks /Delete /F /TN SpotrustAutoPatch 2>$null | Out-Null
}

# 3. Run spotrust with the configured subcommand and flags.
$spotrustArgs = @($env:CMD)
if ($env:PARAM) { $spotrustArgs += $env:PARAM.Split(' ') }
& $env:EXE @spotrustArgs
exit $LASTEXITCODE
