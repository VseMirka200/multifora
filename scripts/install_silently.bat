@echo off
setlocal EnableExtensions

rem A versioned script uses the installer for that version.
set "installer_name=%~n0"
set "installer_name=%installer_name:Multifora-Silent-Install-=Multifora-Setup-%"
if /i "%installer_name%"=="%~n0" goto find_installer
set "installer=%~dp0%installer_name%.exe"
if not exist "%installer%" (
    echo ERROR: Installer "%installer_name%.exe" was not found next to this script.
    exit /b 1
)
goto install

:find_installer
set "installer="
for %%I in ("%~dp0Multifora-Setup-*.exe") do if exist "%%~fI" (
    if defined installer goto installer_count_error
    set "installer=%%~fI"
)
if not defined installer goto installer_count_error

:install
start "" /wait "%installer%" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS
exit /b %errorlevel%

:installer_count_error
echo ERROR: Put this file next to exactly one Multifora-Setup-*.exe file.
exit /b 1
