@echo off
cd /d "%~dp0"

set "BUILD_FLAG=--release"
set "EXE=target\release\messenger-desktop.exe"
set "PROFILE=%~1"

if /i "%~1"=="debug" (
    set "BUILD_FLAG="
    set "EXE=target\debug\messenger-desktop.exe"
    set "PROFILE=%~2"
) else if not exist "%EXE%" (
    if exist "target\debug\messenger-desktop.exe" (
        set "BUILD_FLAG="
        set "EXE=target\debug\messenger-desktop.exe"
    )
)

if not exist "%EXE%" (
    echo Building messenger-desktop - %EXE% ...
    cargo build %BUILD_FLAG% -p messenger-desktop
    if errorlevel 1 (
        echo [ERROR] Build failed.
        pause
        exit /b 1
    )
)

if exist "start_clients.local.bat" call "start_clients.local.bat"
set "DEMO_PASS=%MESSENGER_AUTO_LOGIN_PASSWORD%"
if "%DEMO_PASS%"=="" (
    echo [INFO] MESSENGER_AUTO_LOGIN_PASSWORD is not set - launching without auto-login.
    set "PROFILE=nologin"
)

echo Launching %EXE% ...

if /i "%PROFILE%"=="nologin" (
    set "MESSENGER_AUTO_LOGIN_USER="
    set "MESSENGER_AUTO_LOGIN_PASSWORD="
    set "MESSENGER_PROFILE=alice"
    start "" "%EXE%"
    ping -n 2 127.0.0.1 >nul
    set "MESSENGER_PROFILE=bob"
    start "" "%EXE%"
    exit /b 0
)

if not "%PROFILE%"=="" (
    set "MESSENGER_PROFILE=%PROFILE%"
    set "MESSENGER_AUTO_LOGIN_USER=%PROFILE%"
    set "MESSENGER_AUTO_LOGIN_PASSWORD=%DEMO_PASS%"
    start "" "%EXE%"
    exit /b 0
)

set "MESSENGER_PROFILE=alice"
set "MESSENGER_AUTO_LOGIN_USER=alice"
set "MESSENGER_AUTO_LOGIN_PASSWORD=%DEMO_PASS%"
start "" "%EXE%"
ping -n 2 127.0.0.1 >nul
set "MESSENGER_PROFILE=bob"
set "MESSENGER_AUTO_LOGIN_USER=bob"
set "MESSENGER_AUTO_LOGIN_PASSWORD=%DEMO_PASS%"
start "" "%EXE%"
exit /b 0
