@echo off
setlocal
title CAIE Paper Desk
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo Rust and Cargo are required. Install them from https://rustup.rs/
    pause
    exit /b 1
)

cargo run --release
if errorlevel 1 pause
