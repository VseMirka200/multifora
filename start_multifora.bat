@echo off
setlocal
pushd "%~dp0" || exit /b 1

if not exist "Cargo.toml" (
    echo ERROR: Place this BAT file in the Multifora repository root.
    pause
    popd
    exit /b 1
)

where cargo.exe >nul 2>&1
if errorlevel 1 (
    echo ERROR: Rust and Cargo are not installed or not on PATH.
    echo Install Rust from https://rustup.rs/
    pause
    popd
    exit /b 1
)

cargo run --release --locked -p multifora-app --bin Multifora -- %*
set "RESULT=%ERRORLEVEL%"
if not "%RESULT%"=="0" (
    echo.
    echo Multifora failed with exit code %RESULT%.
    pause
)
popd
exit /b %RESULT%
