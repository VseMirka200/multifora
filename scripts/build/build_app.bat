@echo off
setlocal
powershell.exe -NoLogo -NoProfile -File "%~dp0build_rust.ps1" %*
exit /b %errorlevel%
