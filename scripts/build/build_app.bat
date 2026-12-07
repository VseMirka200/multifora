@echo off
setlocal EnableExtensions DisableDelayedExpansion

if not "%~1"=="" (
    echo Usage: %~nx0
    exit /b 2
)

pushd "%~dp0..\.." || exit /b 1
set "BUILD_PYTHON=python"
if exist ".venv\Scripts\python.exe" set "BUILD_PYTHON=.venv\Scripts\python.exe"

"%BUILD_PYTHON%" -m PyInstaller --noconfirm "%~dp0Multifora.spec"
set "BUILD_EXIT=%errorlevel%"
if "%BUILD_EXIT%"=="0" (
    echo Application: dist\Multifora\Multifora.exe
) else (
    echo ERROR: Application build failed. Check requirements\build.txt in the build environment.
)
popd
exit /b %BUILD_EXIT%
