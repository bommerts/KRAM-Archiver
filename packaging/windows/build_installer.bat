@echo off
setlocal
pwsh -NoProfile -File "%~dp0..\..\build.ps1" -Installer
exit /b %errorlevel%
