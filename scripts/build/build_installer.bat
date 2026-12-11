@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "script_name=%~n0"
if /i "%script_name:~0,25%"=="Multifora-Silent-Install-" goto install_release
powershell.exe -NoLogo -NoProfile -File "%~dp0build_rust_installer.ps1" -BundleEngines %*
exit /b %errorlevel%

:install_release
set "installer=%~dp0Multifora-Setup-%script_name:~25%.exe"
if not exist "%installer%" (
    echo ERROR: Installer "%installer%" was not found next to this script.
    exit /b 1
)
start "" /wait "%installer%" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS
exit /b %errorlevel%
