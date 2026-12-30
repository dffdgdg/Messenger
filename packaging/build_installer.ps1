param(
    [switch]$Build
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
Push-Location $RepoRoot
try {
    # Read workspace version from Cargo.toml
    $cargoText = Get-Content (Join-Path $RepoRoot 'Cargo.toml') -Raw
    if ($cargoText -match '(?m)^version\s*=\s*"([^"]+)"') {
        $Version = $matches[1]
    } else {
        $Version = '0.1.0'
    }

    $ExePath = Join-Path $RepoRoot 'target\release\messenger-desktop.exe'
    if ($Build -or -not (Test-Path $ExePath)) {
        Write-Host "Building release messenger-desktop v$Version..."
        cargo build --release -p messenger-desktop
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    $IsccCmd = Get-Command iscc -ErrorAction SilentlyContinue
    $IsccPath = if ($IsccCmd) { $IsccCmd.Source } else { $null }
    if (-not $IsccPath) {
        $candidates = @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        )
        foreach ($c in $candidates) {
            if (Test-Path $c) { $IsccPath = $c; break }
        }
    }

    if (-not $IsccPath) {
        Write-Host "[ERROR] Inno Setup 6 (ISCC.exe) is not installed."
        Write-Host "Install it manually with:"
        Write-Host "  winget install JRSoftware.InnoSetup"
        Write-Host "Then re-run:"
        Write-Host "  powershell -ExecutionPolicy Bypass -File packaging\build_installer.ps1"
        exit 1
    }

    $IssPath = Join-Path $PSScriptRoot 'installer.iss'
    Write-Host "Compiling installer with $IsccPath (v$Version)..."
    & $IsccPath "/DMyAppVersion=$Version" $IssPath
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $OutFile = Join-Path $RepoRoot "dist\VnutrSet-Setup-$Version-x64.exe"
    if (Test-Path $OutFile) {
        $Info = Get-Item $OutFile
        $Hash = (Get-FileHash $OutFile -Algorithm SHA256).Hash
        Write-Host "INSTALLER_OK=$OutFile"
        Write-Host "SIZE_MB=$([math]::Round($Info.Length / 1MB, 2)) ($($Info.Length) bytes)"
        Write-Host "SHA256=$Hash"
    }
} finally {
    Pop-Location
}
