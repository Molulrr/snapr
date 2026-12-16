@echo off
rem Doppelklick: baut den Snapr-Installer (siehe build-installer.ps1)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-installer.ps1"
echo.
pause
