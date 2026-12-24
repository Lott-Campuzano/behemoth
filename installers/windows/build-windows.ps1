#Requires -Version 5.1
# Empaqueta el binario release de Behemoth para Windows:
#   - ZIP portable con install.cmd / uninstall.cmd
#   - instalador Inno Setup behemoth-<version>-windows-x86_64-setup.exe
[CmdletBinding()]
param(
  [string]$Binary = "",
  [string]$OutDir = "",
  [string]$Iscc = "",
  [switch]$SkipSetup
)

$ErrorActionPreference = 'Stop'

function Fail([string]$Message) {
  Write-Host "[ERROR] $Message"
  exit 1
}

$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..')).TrimEnd('\', '/')
$cargoToml = Join-Path $root 'Cargo.toml'
if (-not (Test-Path -LiteralPath $cargoToml -PathType Leaf)) {
  Fail "No se encontro Cargo.toml en $root"
}
$cargoText = Get-Content -LiteralPath $cargoToml -Raw
if ($cargoText -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
  Fail "No se pudo leer la version de Cargo.toml"
}
$version = $Matches[1]

if ([string]::IsNullOrWhiteSpace($Binary)) {
  $Binary = Join-Path $root 'target\release\behemoth.exe'
}
if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
  Fail "No se encontro el binario release: $Binary. Compila primero con: cargo build --release (o cargo +stable-x86_64-pc-windows-gnu build --release)"
}
$Binary = [System.IO.Path]::GetFullPath($Binary)

if ([string]::IsNullOrWhiteSpace($OutDir)) {
  $OutDir = Join-Path $root 'dist'
}
if (-not (Test-Path -LiteralPath $OutDir)) {
  New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}
$OutDir = [System.IO.Path]::GetFullPath($OutDir)

$installerDir = Join-Path $root 'installers\windows'
$commonDir = Join-Path $root 'installers\common'
foreach ($required in @(
  (Join-Path $installerDir 'install.ps1'),
  (Join-Path $installerDir 'install.cmd'),
  (Join-Path $installerDir 'uninstall.ps1'),
  (Join-Path $installerDir 'uninstall.cmd'),
  (Join-Path $installerDir 'Behemoth.iss'),
  (Join-Path $commonDir 'INSTALACION.txt'),
  (Join-Path $root 'LICENSE')
)) {
  if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
    Fail "Falta un archivo requerido para empaquetar: $required"
  }
}

$pkgName = "behemoth-$version-windows-x86_64"
$stageRoot = Join-Path $OutDir '.stage-windows'
$pkgDir = Join-Path $stageRoot $pkgName

try {
  if (Test-Path -LiteralPath $stageRoot) {
    Remove-Item -LiteralPath $stageRoot -Recurse -Force
  }
  New-Item -ItemType Directory -Path $pkgDir -Force | Out-Null

  Copy-Item -LiteralPath $Binary -Destination (Join-Path $pkgDir 'behemoth.exe') -Force
  foreach ($name in @('install.ps1', 'install.cmd', 'uninstall.ps1', 'uninstall.cmd')) {
    Copy-Item -LiteralPath (Join-Path $installerDir $name) -Destination (Join-Path $pkgDir $name) -Force
  }
  Copy-Item -LiteralPath (Join-Path $commonDir 'INSTALACION.txt') -Destination (Join-Path $pkgDir 'INSTALACION.txt') -Force
  Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $pkgDir 'LICENSE') -Force

  $zipPath = Join-Path $OutDir "$pkgName.zip"
  if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
  Compress-Archive -Path $pkgDir -DestinationPath $zipPath -CompressionLevel Optimal
  if (-not (Test-Path -LiteralPath $zipPath -PathType Leaf)) {
    Fail "No se genero el ZIP portable: $zipPath"
  }
  Write-Host "[OK] Windows ZIP portable: $zipPath"

  if (-not $SkipSetup) {
    if ([string]::IsNullOrWhiteSpace($Iscc)) {
      if (-not [string]::IsNullOrWhiteSpace($env:ISCC)) {
        $Iscc = $env:ISCC
      } else {
        $cmd = Get-Command iscc.exe -ErrorAction SilentlyContinue
        if ($cmd) { $Iscc = $cmd.Source }
      }
    }
    if ([string]::IsNullOrWhiteSpace($Iscc)) {
      $candidates = New-Object System.Collections.Generic.List[string]
      foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles, $env:LOCALAPPDATA)) {
        if (-not [string]::IsNullOrWhiteSpace($base)) {
          if ($base -ieq $env:LOCALAPPDATA) {
            [void]$candidates.Add((Join-Path $base 'Programs\Inno Setup 6\ISCC.exe'))
          } else {
            [void]$candidates.Add((Join-Path $base 'Inno Setup 6\ISCC.exe'))
          }
        }
      }
      foreach ($cand in $candidates) {
        if (Test-Path -LiteralPath $cand -PathType Leaf) { $Iscc = $cand; break }
      }
    }
    if ([string]::IsNullOrWhiteSpace($Iscc) -or -not (Test-Path -LiteralPath $Iscc -PathType Leaf)) {
      Fail "No se encontro ISCC.exe (Inno Setup 6). Instalalo con: choco install innosetup -y (o usa -SkipSetup para generar solo el ZIP)."
    }

    $issPath = Join-Path $installerDir 'Behemoth.iss'
    $oldPref = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
      $isccArgs = @(
        "/DAppVersion=$version",
        "/DSourceDir=$pkgDir",
        "/DOutputDir=$OutDir",
        $issPath
      )
      & $Iscc @isccArgs
      $isccCode = $LASTEXITCODE
    } finally {
      $ErrorActionPreference = $oldPref
    }
    if ($isccCode -ne 0) {
      Fail "ISCC fallo al compilar $issPath (codigo $isccCode)"
    }
    $setupPath = Join-Path $OutDir "$pkgName-setup.exe"
    if (-not (Test-Path -LiteralPath $setupPath -PathType Leaf)) {
      Fail "No se genero el instalador Inno Setup: $setupPath"
    }
    Write-Host "[OK] Windows instalador Inno Setup: $setupPath"
  } else {
    Write-Host "[AVISO] -SkipSetup: no se genero el instalador .exe de Inno Setup"
  }

  Write-Host ''
  Write-Host "[OK] Paquetes Windows generados en $OutDir"
  foreach ($artifact in @($zipPath, (Join-Path $OutDir "$pkgName-setup.exe"))) {
    if (Test-Path -LiteralPath $artifact -PathType Leaf) {
      $hash = (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
      $size = (Get-Item -LiteralPath $artifact).Length
      Write-Host "     $(Split-Path -Leaf $artifact) ($size bytes)"
      Write-Host "     SHA256 $hash"
    }
  }
} finally {
  if (Test-Path -LiteralPath $stageRoot) {
    Remove-Item -LiteralPath $stageRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
}
exit 0
