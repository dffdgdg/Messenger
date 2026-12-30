@echo off
title Messenger API Server
cd /d "%~dp0"

if not exist "deploy\.env" (
    echo [ERROR] File deploy\.env not found.
    pause
    exit /b 1
)

set "MODE=%~1"
powershell -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; $mode='%MODE%'; $db=docker ps --filter 'name=messenger-rs-db' --format '{{.Names}}' 2>$null; $rd=docker ps --filter 'name=messenger-rs-redis' --format '{{.Names}}' 2>$null; if(-not $db -or -not $rd){ Write-Host 'Starting PostgreSQL and Redis...'; docker compose -f deploy\docker-compose.yml --env-file deploy\.env up -d postgres redis }; Get-Content 'deploy\.env' | ForEach-Object { if($_ -match '^\s*([^#][^=]+)=(.*)$'){ Set-Item -Path ('Env:'+$matches[1].Trim()) -Value $matches[2].Trim() } }; $lk=docker ps --filter 'name=messenger-rs-livekit' --format '{{.Names}}' 2>$null; if($lk){ $env:LIVEKIT_URL='ws://127.0.0.1:7880'; $env:LIVEKIT_API_URL='http://127.0.0.1:7880'; Write-Host 'LiveKit detected: calls signaling enabled.' }; $pg=[Uri]::EscapeDataString($env:POSTGRES_PASSWORD); $rp=[Uri]::EscapeDataString($env:REDIS_PASSWORD); $env:DATABASE_URL='postgres://'+$env:POSTGRES_USER+':'+$pg+'@127.0.0.1:5432/'+$env:POSTGRES_DB; $env:REDIS_URL='redis://:'+$rp+'@127.0.0.1:6379/'; $env:COOKIE_SECURE='false'; $lan=Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue | Where-Object { $_.InterfaceAlias -notlike '*Loopback*' -and $_.IPAddress -notlike '169.254*' -and $_.IPAddress -notlike '172.17.*' } | Select-Object -First 1 -ExpandProperty IPAddress; if($lan){ Write-Host ('Wi-Fi/LAN URL for Android: http://'+$lan+':8080') }; $rel='target\release\messenger-server-api.exe'; $dbg='target\debug\messenger-server-api.exe'; if($mode -eq 'debug'){ $exe=$dbg } elseif(Test-Path $rel){ $exe=$rel } else { $exe=$dbg }; if(Test-Path $exe){ Write-Host ('Starting Messenger API ('+$exe+') on http://0.0.0.0:8080 (local: http://127.0.0.1:8080) ...'); & $exe } elseif($mode -eq 'debug'){ Write-Host 'Building debug Messenger API...'; cargo run -p messenger-server-api --bin messenger-server-api } else { Write-Host 'Building release Messenger API...'; cargo run --release -p messenger-server-api --bin messenger-server-api }"

if errorlevel 1 (
    echo.
    echo [ERROR] Server exited with an error.
)
pause
