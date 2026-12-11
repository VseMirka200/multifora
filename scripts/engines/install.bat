@echo off
setlocal
pushd "%~dp0..\.." || exit /b 1
cargo run --locked --bin multifora -- --install-engine %*
set "EXIT_CODE=%errorlevel%"
popd
exit /b %EXIT_CODE%
