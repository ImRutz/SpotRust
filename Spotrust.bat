@echo off
setlocal

:: Spotrust - a Rust-powered Spotify patcher (modelled after SpotX's .bat launchers).
:: Double-click launcher: installs Spotify if missing, backs up xpui.spa, patches Spotify, verifies the result.
::
:: Flags passed to "spotrust patch"; separate multiple flags with a space:
::   --hide-podcasts    hide podcast / episode / audiobook shelves on Home
::   --no-hide-upgrade  keep the "Upgrade to Premium" buttons
::   --cache-limit 4000 raise the offline cache limit in MB (500-20000)
::   --no-stop          do not close a running Spotify.exe before patching
::   -y                 skip the confirmation prompt
set "PARAM="
set "CMD=patch"
:: 1 = when the Spotify desktop client is missing, download and silently install it first.
::     Installs the known-good Spotify 1.2.63.394 build (newest single-bundle xpui.js
::     build the bundled patches match), then patches it. Skipped when Spotify is installed.
set "GETSPOTIFY=1"

:: Always fetch the newest release binary and replace the installed copy.
set "URL=https://github.com/ImRutz/Spotrust/releases/latest/download/spotrust.exe"
set "DIR=%LOCALAPPDATA%\Programs\Spotrust"
set "EXE=%DIR%\spotrust.exe"

echo.
echo   Spotrust - fetching the latest release binary...
"%SYSTEMROOT%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; New-Item -ItemType Directory -Force -Path $env:DIR | Out-Null; iwr -useb $env:URL -OutFile $env:EXE; Write-Host ('  installed: ' + (Join-Path $env:DIR 'spotrust.exe') + ' (' + (& $env:EXE --version) + ')'); $spa = Join-Path $env:APPDATA 'Spotify\Apps\xpui.spa'; if ($env:GETSPOTIFY -eq '1' -and -not (Test-Path -LiteralPath $spa)) { Write-Host '  Spotify desktop not found - downloading the installer...'; $setup = Join-Path $env:TEMP 'SpotifySetup.exe'; $ok = $false; foreach ($u in @('https://loadspot.amd64fox1.workers.dev/download/spotify_installer-1.2.63.394.g126b0d89-x64.exe', 'https://download.scdn.co/SpotifySetup.exe')) { try { iwr -useb -UserAgent 'Mozilla/5.0' -Uri $u -OutFile $setup; $ok = $true; break } catch { Write-Host ('  download failed: ' + $u) } }; if (-not $ok) { throw 'could not download the Spotify installer - check your connection and run this launcher again.' }; Start-Process -FilePath $setup -ArgumentList '/silent' | Out-Null; for ($i=0; $i -lt 150 -and -not (Test-Path -LiteralPath $spa); $i++) { Start-Sleep -Seconds 2 }; if (-not (Test-Path -LiteralPath $spa)) { throw 'Spotify installer finished but Apps\xpui.spa was not found - open Spotify once and run this launcher again.' }; Start-Sleep -Seconds 3; Write-Host '  Spotify installed.' }; $a = @($env:CMD); if ($env:PARAM) { $a += $env:PARAM.Split(' ') }; & $env:EXE @a"
set "CODE=%ERRORLEVEL%"

if not "%CODE%"=="0" (
    echo.
    echo   Spotrust exited with code %CODE%. Read the messages above for the reason.
)
echo.
pause
exit /b %CODE%
