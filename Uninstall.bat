@echo off
setlocal

:: Spotrust - a Rust-powered Spotify patcher (modelled after SpotX's .bat launchers).
:: Restores the original xpui.spa from the Spotrust backup and removes the backup.
::
:: Flags passed to "spotrust restore"; separate multiple flags with a space:
::   --hide-podcasts    hide podcast / episode / audiobook shelves on Home
::   --no-hide-upgrade  keep the "Upgrade to Premium" buttons
::   --cache-limit 4000 raise the offline cache limit in MB (500-20000)
::   --no-stop          do not close a running Spotify.exe before patching
::   -y                 skip the confirmation prompt
set "PARAM=--remove-backup"
set "CMD=restore"

:: Always fetch the newest release binary and replace the installed copy.
set "URL=https://github.com/ImRutz/Spotrust/releases/latest/download/spotrust.exe"
set "DIR=%LOCALAPPDATA%\Programs\Spotrust"
set "EXE=%DIR%\spotrust.exe"

echo.
echo   Spotrust - fetching the latest release binary...
"%SYSTEMROOT%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; New-Item -ItemType Directory -Force -Path $env:DIR | Out-Null; iwr -useb $env:URL -OutFile $env:EXE; Write-Host ('  installed: ' + (Join-Path $env:DIR 'spotrust.exe') + ' (' + (& $env:EXE --version) + ')'); $a = @($env:CMD); if ($env:PARAM) { $a += $env:PARAM.Split(' ') }; & $env:EXE @a"
set "CODE=%ERRORLEVEL%"

if not "%CODE%"=="0" (
    echo.
    echo   Spotrust exited with code %CODE%. Read the messages above for the reason.
)
echo.
pause
exit /b %CODE%
