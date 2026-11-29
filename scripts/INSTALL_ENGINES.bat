@echo off
setlocal
cd /d "%~dp0.."
set "VENV_PY=.venv\Scripts\python.exe"
if exist "%VENV_PY%" (
    "%VENV_PY%" -m scripts.install_engines %*
) else (
    py -3.15 -m scripts.install_engines %*
)
exit /b %errorlevel%
