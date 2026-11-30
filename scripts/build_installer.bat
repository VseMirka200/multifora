@echo off
setlocal EnableExtensions DisableDelayedExpansion

rem Копия в релизе запускает установщик той же версии.
set "script_name=%~n0"
if /i "%script_name:~0,25%"=="Multifora-Silent-Install-" goto install_release

pushd "%~dp0.." || exit /b 1
if not "%~2"=="" goto usage
if "%~1"=="" goto build_app
if /i "%~1"=="--app-only" goto build_app
if /i "%~1"=="--skip-app-build" goto app_ready

:usage
echo Usage: %~nx0 [--app-only ^| --skip-app-build]
popd
exit /b 2

:build_app
set "BUILD_PYTHON=python"
if exist ".venv\Scripts\python.exe" set "BUILD_PYTHON=.venv\Scripts\python.exe"
"%BUILD_PYTHON%" -m PyInstaller --noconfirm Multifora.spec
if not "%errorlevel%"=="0" goto error
if /i "%~1"=="--app-only" (
    echo Application: dist\Multifora\Multifora.exe
    popd
    exit /b 0
)

:app_ready
for %%F in (
    "dist\Multifora\Multifora.exe"
    "dist\Multifora\_internal\engines\releases.json"
    "dist\Multifora\_internal\assets\icon.ico"
    "dist\Multifora\_internal\licenses\LICENSE"
    "dist\Multifora\_internal\licenses\Multifora-and-ArtCraft.txt"
) do if not exist "%%~F" (
    echo ERROR: Missing %%~F. Build Multifora with PyInstaller first.
    goto error
)

set "ISCC_EXE="
for %%I in (
    "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
    "%ProgramFiles%\Inno Setup 6\ISCC.exe"
    "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
) do if not defined ISCC_EXE if exist "%%~I" set "ISCC_EXE=%%~I"
if not defined ISCC_EXE for /f "delims=" %%I in ('where ISCC.exe 2^>nul') do if not defined ISCC_EXE set "ISCC_EXE=%%I"
if not defined ISCC_EXE (
    echo ERROR: Inno Setup 6 compiler was not found.
    goto error
)

set "APP_VERSION="
for /f "tokens=3" %%V in ('findstr /b /c:"APP_VERSION = " "app\core\app_identity.py"') do set "APP_VERSION=%%~V"
if not defined APP_VERSION (
    echo ERROR: Could not read APP_VERSION from app\core\app_identity.py.
    goto error
)

"%ISCC_EXE%" /Qp "/DMyAppVersion=%APP_VERSION%" "scripts\installer.iss"
if not "%errorlevel%"=="0" goto error
copy /y "%~f0" "dist\installer\Multifora-Silent-Install-%APP_VERSION%.bat" >nul
if not "%errorlevel%"=="0" goto error

echo Installer: dist\installer\Multifora-Setup-%APP_VERSION%.exe
popd
exit /b 0

:error
popd
exit /b 1

:install_release
set "installer=%~dp0Multifora-Setup-%script_name:~25%.exe"
if not exist "%installer%" (
    echo ERROR: Installer "%installer%" was not found next to this script.
    exit /b 1
)
start "" /wait "%installer%" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS
exit /b %errorlevel%
