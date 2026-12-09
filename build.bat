@echo off
setlocal
cd /d "%~dp0"

REM Usage: build.bat [cli]   (default = full build with GUI; "cli" = lean CLI-only)
REM Build into the project's own target\ folder, ignoring any global CARGO_TARGET_DIR
set "CARGO_TARGET_DIR=%~dp0target"
set "CARGO_BUILD_BUILD_DIR="

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] cargo not found. Install Rust from https://rustup.rs
    exit /b 1
)

if /i "%~1"=="cli" (
    echo Building CLI-only release...
    cargo build --release --no-default-features
) else (
    echo Building release with GUI...
    cargo build --release
)
if errorlevel 1 (
    echo [ERROR] Build failed.
    exit /b 1
)

if not exist dist mkdir dist
copy /y "target\release\cleanr.exe" "dist\cleanr.exe" >nul
if errorlevel 1 (
    echo [ERROR] Could not copy exe to dist.
    exit /b 1
)

if exist "%USERPROFILE%\.cargo\bin\cleanr.exe" (
    copy /y "target\release\cleanr.exe" "%USERPROFILE%\.cargo\bin\cleanr.exe" >nul
    if errorlevel 1 (
        echo [WARN] Could not update %USERPROFILE%\.cargo\bin\cleanr.exe (close cleanr first^).
    ) else (
        echo Updated: %USERPROFILE%\.cargo\bin\cleanr.exe
    )
)

REM Build Windows installer into dist\ when Inno Setup (ISCC.exe) is installed
set "ISCC="
for /f "delims=" %%I in ('where iscc 2^>nul') do if not defined ISCC set "ISCC=%%I"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"

if defined ISCC (
    for /f "tokens=2 delims==" %%V in ('findstr /r "^version *= *" Cargo.toml') do (
        set "APP_VER=%%~V"
    )
    setlocal enabledelayedexpansion
    set "APP_VER=!APP_VER: =!"
    set "APP_VER=!APP_VER:"=!"
    echo Building installer cleanr-setup-!APP_VER!.exe...
    "!ISCC!" "/DAppVersion=!APP_VER!" installer\cleanr.iss
    if errorlevel 1 (
        endlocal
        echo [ERROR] Installer build failed.
        exit /b 1
    )
    endlocal
) else (
    echo [INFO] Inno Setup not found; skipped installer build. Install with: winget install JRSoftware.InnoSetup
)

echo.
echo Done: %~dp0dist\cleanr.exe
endlocal
