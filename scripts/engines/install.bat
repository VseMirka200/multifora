@echo off
setlocal
cd /d "%~dp0..\.." || exit /b 1
set "ENGINE_PYTHON=.venv\Scripts\python.exe"
if exist "%ENGINE_PYTHON%" (
    "%ENGINE_PYTHON%" --version >nul 2>&1
    if not errorlevel 1 goto run
)
set "ENGINE_PYTHON=python"
"%ENGINE_PYTHON%" --version >nul 2>&1
if not errorlevel 1 goto run

py -3.15 -m scripts.engines.install %*
goto done

:run
"%ENGINE_PYTHON%" -m scripts.engines.install %*

:done
set "ENGINE_EXIT=%errorlevel%"
if "%~1"=="" pause
exit /b %ENGINE_EXIT%
