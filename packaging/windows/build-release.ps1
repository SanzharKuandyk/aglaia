[CmdletBinding()]
param(
    [switch]$SkipBuild,
    [switch]$RequireInstaller
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Push-Location $repoRoot
try {
    $cargoToml = Get-Content -Path (Join-Path $repoRoot "Cargo.toml") -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw "Could not determine package version from Cargo.toml"
    }
    $version = $Matches[1]

    if (-not $SkipBuild) {
        cargo build --frozen --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --frozen --release failed with exit code $LASTEXITCODE"
        }
    }

    $binaryPath = Join-Path $repoRoot "target\release\insomnia.exe"
    if (-not (Test-Path $binaryPath)) {
        throw "Missing release binary at $binaryPath"
    }

    $distDir = Join-Path $repoRoot "target\dist"
    if (Test-Path $distDir) {
        Remove-Item -Path $distDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $distDir -Force | Out-Null

    # 1. Portable archive (zero OS integration, runs from any folder).
    $portableStage = Join-Path $distDir "portable-stage"
    New-Item -ItemType Directory -Path $portableStage -Force | Out-Null
    Copy-Item $binaryPath -Destination $portableStage
    Copy-Item (Join-Path $repoRoot "LICENSE") -Destination $portableStage
    Copy-Item (Join-Path $repoRoot "README.md") -Destination $portableStage
    Copy-Item (Join-Path $repoRoot "config\editor.example.txt") -Destination $portableStage

    $portableZip = Join-Path $distDir "Insomnia-$version-windows-x64-portable.zip"
    Compress-Archive -Path (Join-Path $portableStage "*") -DestinationPath $portableZip -CompressionLevel Optimal
    Remove-Item -Path $portableStage -Recurse -Force

    $artifacts = [System.Collections.Generic.List[string]]::new()
    $artifacts.Add($portableZip)

    # 2. Per-user Inno Setup installer.
    $isccCmd = Get-Command iscc -ErrorAction SilentlyContinue
    $isccPath = if ($isccCmd) {
        $isccCmd.Source
    } elseif (Test-Path "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") {
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    } elseif (Test-Path "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") {
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    } else {
        $null
    }

    if ($isccPath) {
        $issPath = Join-Path $PSScriptRoot "insomnia.iss"
        & $isccPath "/DAppVersion=$version" "/DBinaryPath=$binaryPath" "/DOutputDir=$distDir" $issPath
        if ($LASTEXITCODE -ne 0) {
            throw "ISCC failed with exit code $LASTEXITCODE"
        }
        $setupExe = Join-Path $distDir "Insomnia-$version-windows-x64-setup.exe"
        if (-not (Test-Path $setupExe)) {
            throw "Expected installer was not generated at $setupExe"
        }
        $artifacts.Add($setupExe)
    } elseif ($RequireInstaller) {
        throw "Inno Setup 6 (ISCC.exe) is required to build the Windows installer."
    } else {
        Write-Warning "Inno Setup 6 (ISCC.exe) not found; built portable archive only."
    }

    # 3. Deterministic SHA-256 manifest verified by the in-app updater.
    $checksumLines = foreach ($file in ($artifacts | Sort-Object)) {
        $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $name = Split-Path -Path $file -Leaf
        "$hash  $name"
    }
    $checksumPath = Join-Path $distDir "SHA256SUMS.txt"
    [System.IO.File]::WriteAllText($checksumPath, ($checksumLines -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))

    Write-Output "Built Insomnia $version release artifacts in $distDir"
    Get-ChildItem $distDir | Format-Table -AutoSize Name, Length
}
finally {
    Pop-Location
}
