#Requires -Version 5.1
# Prueba de humo del instalador/desinstalador de Behemoth en Windows.
# Usa un hogar y AppData de sandbox, pero modifica temporalmente el PATH del
# usuario (HKCU\Environment) y lo restaura/verifica al final.
[CmdletBinding()]
param(
  [string]$ZipPath = "",
  [string]$SetupPath = "",
  [switch]$SkipPortable,
  [switch]$SkipSetup,
  [switch]$TestDocker,
  [switch]$KeepSandbox
)

$ErrorActionPreference = 'Stop'
$script:Checks = 0
$script:AppGuid = '{B7E9C2A4-3D61-4F58-9A0E-6C2D1F8B7A35}'

function Assert-True {
  param([bool]$Condition, [string]$Message)
  $script:Checks += 1
  if ($Condition) {
    Write-Host "[OK] $Message"
  } else {
    throw "ASSERT FALLO: $Message"
  }
}

function Invoke-Captured {
  param([string]$File, [string[]]$Arguments = @(), [string]$WorkDir = '')
  $old = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  $pushed = $false
  try {
    if ($WorkDir) { Push-Location -LiteralPath $WorkDir; $pushed = $true }
    $output = & $File @Arguments 2>&1 | Out-String
    $code = $LASTEXITCODE
  } finally {
    if ($pushed) { Pop-Location }
    $ErrorActionPreference = $old
  }
  return [pscustomobject]@{ Code = $code; Output = $output }
}

function Get-UserPathInfo {
  $raw = $null
  $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
  $key = $null
  try {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
    if ($null -ne $key) {
      $val = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
      if ($null -ne $val) {
        $raw = [string]$val
        $kind = $key.GetValueKind('Path')
      }
    }
  } finally {
    if ($null -ne $key) { $key.Close() }
  }
  return [pscustomobject]@{ Raw = $raw; Kind = $kind }
}

function Restore-UserPath {
  param([object]$Original)
  $key = $null
  try {
    if ($null -eq $Original.Raw) {
      $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
      if ($null -ne $key) { $key.DeleteValue('Path', $false) }
    } else {
      $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
      $key.SetValue('Path', [string]$Original.Raw, [Microsoft.Win32.RegistryValueKind]$Original.Kind)
    }
  } catch { } finally {
    if ($null -ne $key) { $key.Close() }
  }
}

function Remove-TestRegistryKeys {
  $base = $null
  try {
    $base = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall', $true)
    if ($null -ne $base) {
      foreach ($name in @('Behemoth', ($script:AppGuid + '_is1'))) {
        try { $base.DeleteSubKeyTree($name, $false) } catch { }
      }
    }
  } catch { } finally {
    if ($null -ne $base) { $base.Close() }
  }
}

function Wait-PathGone {
  param([string]$Path, [int]$Seconds = 20)
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Test-Path -LiteralPath $Path) -and ((Get-Date) -lt $deadline)) {
    Start-Sleep -Milliseconds 300
  }
  return (-not (Test-Path -LiteralPath $Path))
}

function Test-PathListContains {
  param([string]$Raw, [string]$Dir)
  if ($null -eq $Raw) { return $false }
  $target = [System.IO.Path]::GetFullPath($Dir).TrimEnd('\').ToLowerInvariant()
  foreach ($part in @($Raw -split ';')) {
    $p = $part.Trim().Trim('"').Trim()
    if (-not $p) { continue }
    try { $p = [Environment]::ExpandEnvironmentVariables($p) } catch { }
    try { $p = [System.IO.Path]::GetFullPath($p) } catch { }
    if ($p.TrimEnd('\').ToLowerInvariant() -eq $target) { return $true }
  }
  return $false
}

$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..')).TrimEnd('\', '/')
if (-not $SkipPortable -and [string]::IsNullOrWhiteSpace($ZipPath)) {
  $found = @(Get-ChildItem -LiteralPath (Join-Path $root 'dist') -Filter 'behemoth-*-windows-x86_64.zip' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending)
  if ($found.Count -gt 0) { $ZipPath = $found[0].FullName }
}
if (-not $SkipPortable) {
  if ([string]::IsNullOrWhiteSpace($ZipPath) -or -not (Test-Path -LiteralPath $ZipPath -PathType Leaf)) {
    throw "No se encontro el ZIP portable. Ejecuta installers\windows\build-windows.ps1 o pasa -ZipPath."
  }
}
if (-not $SkipSetup -and -not [string]::IsNullOrWhiteSpace($SetupPath)) {
  if (-not (Test-Path -LiteralPath $SetupPath -PathType Leaf)) {
    throw "No se encontro el instalador Inno Setup: $SetupPath"
  }
}
if ([string]::IsNullOrWhiteSpace($SetupPath)) { $SkipSetup = $true }

$baseTemp = [System.IO.Path]::GetTempPath()
$sandbox = Join-Path $baseTemp ('behemoth-smoke-' + [guid]::NewGuid().ToString('N').Substring(0, 10))
$homeDir = Join-Path $sandbox 'home'
$localDir = Join-Path $sandbox 'localappdata'
$roamingDir = Join-Path $homeDir 'AppData\Roaming'
$tempDir = Join-Path $sandbox 'temp'
$oneDriveDir = Join-Path $sandbox 'OneDrive'
$xdgDir = Join-Path $sandbox 'xdg'
$customHome = Join-Path $sandbox 'extra\behemoth-home'
$customLogs = Join-Path $sandbox 'custom-logs\behemoth\logs'
$cwdProject = Join-Path $homeDir 'work\cwd-project'
$cwdSub = Join-Path $cwdProject 'sub\deep'
$prunedFile = Join-Path $homeDir 'projects\demo\node_modules\pkg\.behemoth\keep.txt'

$envNames = @('USERPROFILE', 'LOCALAPPDATA', 'APPDATA', 'HOME', 'OneDrive', 'TEMP', 'TMP', 'BEHEMOTH_HOME', 'BEHEMOTH_GLOBAL_LOGS_DIR', 'XDG_STATE_HOME')
$savedEnv = @{}
foreach ($n in $envNames) { $savedEnv[$n] = [Environment]::GetEnvironmentVariable($n, 'Process') }
$originalPath = Get-UserPathInfo

$preexistingKeys = @()
if (Test-Path -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Behemoth') { $preexistingKeys += 'Behemoth' }
if (Test-Path -LiteralPath ('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\' + $script:AppGuid + '_is1')) { $preexistingKeys += ($script:AppGuid + '_is1') }
if ($preexistingKeys.Count -gt 0) {
  throw "Existen claves de desinstalacion previas de Behemoth; desinstala primero. Claves: $($preexistingKeys -join ', ')"
}

function New-Dir([string]$Path) {
  if (-not (Test-Path -LiteralPath $Path)) { New-Item -ItemType Directory -Path $Path -Force | Out-Null }
}
function New-File([string]$Path, [string]$Content = 'x') {
  New-Dir (Split-Path -Parent $Path)
  Set-Content -LiteralPath $Path -Value $Content -Encoding ASCII
}

function New-Fixtures {
  New-File (Join-Path $homeDir '.behemoth\unbox.json') '{}'
  New-File (Join-Path $homeDir '.behemoth\unbox.log') 'log'
  New-File (Join-Path $homeDir '.local\state\behemoth\ai-outside-project\alerts.json') '[]'
  New-File (Join-Path $homeDir 'projects\demo\.behemoth\room.json') '{}'
  New-File $prunedFile 'preservar'
  New-File (Join-Path $homeDir 'Documents\Behemoth\logs\global.log') 'log'
  New-File (Join-Path $localDir 'behemoth\ai-outside-project\alerts.json') '[]'
  New-File (Join-Path $oneDriveDir 'Documents\Behemoth\logs\global.log') 'log'
  New-File (Join-Path $tempDir 'behemoth\junk.txt') 'tmp'
  New-File (Join-Path $tempDir 'behemoth-test-123\junk.txt') 'tmp'
  New-File (Join-Path $tempDir 'unrelated.tmp') 'conservar'
  New-File (Join-Path $xdgDir 'behemoth\ai-outside-project\alerts.json') '[]'
  New-File (Join-Path $customHome 'unbox.json') '{}'
  New-File (Join-Path $customHome 'unbox.log') 'log'
  New-File (Join-Path $customLogs 'global.log') 'log'
  New-File (Join-Path $cwdProject '.behemoth\logs\proyecto.log') 'log'
  New-Dir $cwdSub
}

function Assert-FixturesGone {
  param([string]$Stage)
  $gone = @(
    (Join-Path $homeDir '.behemoth'),
    (Join-Path $homeDir '.local\state\behemoth'),
    (Join-Path $homeDir 'projects\demo\.behemoth'),
    (Join-Path $homeDir 'Documents\Behemoth'),
    (Join-Path $localDir 'behemoth'),
    (Join-Path $oneDriveDir 'Documents\Behemoth'),
    (Join-Path $tempDir 'behemoth'),
    (Join-Path $tempDir 'behemoth-test-123'),
    (Join-Path $xdgDir 'behemoth'),
    $customHome,
    $customLogs,
    (Join-Path $sandbox 'custom-logs\behemoth'),
    (Join-Path $cwdProject '.behemoth')
  )
  foreach ($p in $gone) {
    Assert-True (-not (Test-Path -LiteralPath $p)) "[$Stage] Sin rastro: $p"
  }
  Assert-True (Test-Path -LiteralPath $prunedFile) "[$Stage] Se conserva .behemoth dentro de node_modules"
  Assert-True (Test-Path -LiteralPath (Join-Path $tempDir 'unrelated.tmp')) "[$Stage] Se conservan temporales ajenos"
}

function Assert-UserPathRestored {
  param([string]$Stage)
  $current = Get-UserPathInfo
  Assert-True ($current.Raw -ceq $originalPath.Raw) "[$Stage] PATH del usuario restaurado exactamente"
}

$success = $false
$dockerInfo = $null
$dockerPreserved = $false
$dockerPreserveTag = ''
$dockerOriginalExisted = $false
$dockerTestImage = ''

try {
  New-Item -ItemType Directory -Path $sandbox -Force | Out-Null
  foreach ($d in @($homeDir, $localDir, $roamingDir, $tempDir, $oneDriveDir, $xdgDir, $cwdSub)) { New-Dir $d }

  [Environment]::SetEnvironmentVariable('USERPROFILE', $homeDir, 'Process')
  [Environment]::SetEnvironmentVariable('HOME', $homeDir, 'Process')
  [Environment]::SetEnvironmentVariable('LOCALAPPDATA', $localDir, 'Process')
  [Environment]::SetEnvironmentVariable('APPDATA', $roamingDir, 'Process')
  [Environment]::SetEnvironmentVariable('OneDrive', $oneDriveDir, 'Process')
  [Environment]::SetEnvironmentVariable('TEMP', $tempDir, 'Process')
  [Environment]::SetEnvironmentVariable('TMP', $tempDir, 'Process')
  [Environment]::SetEnvironmentVariable('BEHEMOTH_HOME', $customHome, 'Process')
  [Environment]::SetEnvironmentVariable('BEHEMOTH_GLOBAL_LOGS_DIR', $customLogs, 'Process')
  [Environment]::SetEnvironmentVariable('XDG_STATE_HOME', $xdgDir, 'Process')

  $installDir = Join-Path $localDir 'Programs\Behemoth'
  $startMenuDir = Join-Path $roamingDir 'Microsoft\Windows\Start Menu\Programs\Behemoth'
  $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Behemoth'
  $innoKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\' + $script:AppGuid + '_is1'

  # Preparar Docker opcional: preservar la imagen original con un tag temporal.
  if ($TestDocker) {
    $dockerCmd = Get-Command docker.exe -ErrorAction SilentlyContinue
    if ($dockerCmd) {
      $di = Invoke-Captured -File $dockerCmd.Source -Arguments @('info')
      if ($di.Code -eq 0) {
        $dockerInfo = $dockerCmd.Source
        $img = Invoke-Captured -File $dockerInfo -Arguments @('image', 'inspect', 'behemoth-room:local')
        if ($img.Code -eq 0) {
          $dockerOriginalExisted = $true
          $dockerPreserveTag = 'behemoth-room:smoke-preserve-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
          $tag = Invoke-Captured -File $dockerInfo -Arguments @('tag', 'behemoth-room:local', $dockerPreserveTag)
          Assert-True ($tag.Code -eq 0) "Imagen behemoth-room:local preservada como $dockerPreserveTag"
          $dockerPreserved = $true
          $dockerTestImage = 'behemoth-room:local'
        } else {
          $imgs = Invoke-Captured -File $dockerInfo -Arguments @('images', '-q')
          if ($imgs.Code -eq 0) {
            $ids = @($imgs.Output -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^[0-9a-f]{12,}$' })
            if ($ids.Count -gt 0) {
              $dockerTestImage = $ids[0]
              $tag = Invoke-Captured -File $dockerInfo -Arguments @('tag', $dockerTestImage, 'behemoth-room:local')
              Assert-True ($tag.Code -eq 0) "Imagen de prueba behemoth-room:local creada desde $dockerTestImage"
            }
          }
        }
        if ($dockerTestImage) {
          & $dockerInfo rm -f behemoth-smoke-room *> $null
          $run = Invoke-Captured -File $dockerInfo -Arguments @('run', '-d', '--name', 'behemoth-smoke-room', '--label', 'behemoth.room=true', $dockerTestImage, 'sleep', '600')
          if ($run.Code -ne 0) {
            Write-Host "[AVISO] No se pudo crear el contenedor Docker de prueba: $($run.Output.Trim())"
          }
        }
      } else {
        Write-Host "[INFO] Docker no esta activo; se omite la prueba de limpieza Docker"
      }
    }
  }

  if (-not $SkipPortable) {
    $zip = [System.IO.Path]::GetFullPath($ZipPath)
    $extractRoot = Join-Path $sandbox 'extract'
    New-Dir $extractRoot
    Expand-Archive -LiteralPath $zip -DestinationPath $extractRoot -Force
    $pkgDir = @(Get-ChildItem -LiteralPath $extractRoot -Directory | Select-Object -First 1)[0].FullName
    Assert-True (Test-Path -LiteralPath (Join-Path $pkgDir 'install.cmd')) "ZIP portable contiene install.cmd"
    Assert-True (Test-Path -LiteralPath (Join-Path $pkgDir 'behemoth.exe')) "ZIP portable contiene behemoth.exe"

    # --- Ciclo 1: instalacion portable, DryRun y desinstalacion desde la copia instalada ---
    New-Fixtures
    $r = Invoke-Captured -File (Join-Path $pkgDir 'install.cmd') -WorkDir $pkgDir
    Assert-True ($r.Code -eq 0) "install.cmd portable termina con codigo 0 (obtenido $($r.Code))"
    if ($r.Code -ne 0) { Write-Host $r.Output }

    foreach ($f in @('behemoth.exe', 'uninstall.ps1', 'uninstall.cmd', 'INSTALACION.txt', 'LICENSE')) {
      Assert-True (Test-Path -LiteralPath (Join-Path $installDir $f) -PathType Leaf) "Instalado $f"
    }
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $installDir 'install.ps1'))) "install.ps1 no queda dentro de la instalacion"
    $ver = Invoke-Captured -File (Join-Path $installDir 'behemoth.exe') -Arguments @('--version')
    Assert-True ($ver.Code -eq 0 -and $ver.Output -match '^behemoth\s+\S+') "Binario instalado responde --version: $($ver.Output.Trim())"

    $pathAfter = Get-UserPathInfo
    Assert-True (Test-PathListContains -Raw $pathAfter.Raw -Dir $installDir) "PATH del usuario contiene la carpeta instalada"
    Assert-True (Test-Path -LiteralPath $uninstallKey) "Registro de Aplicaciones Behemoth creado"
    $props = Get-ItemProperty -LiteralPath $uninstallKey
    Assert-True ($props.DisplayName -eq 'Behemoth') "Registro DisplayName=Behemoth"
    Assert-True ($props.DisplayVersion -eq ($ver.Output.Trim() -replace '^behemoth\s+', '')) "Registro DisplayVersion coincide con el binario"
    Assert-True ([string]$props.UninstallString -like '*uninstall.ps1*') "Registro UninstallString apunta a uninstall.ps1"
    Assert-True ($props.NoModify -eq 1 -and $props.NoRepair -eq 1) "Registro NoModify/NoRepair"
    Assert-True (Test-Path -LiteralPath (Join-Path $startMenuDir 'Behemoth.lnk')) "Acceso directo Behemoth.lnk creado"
    Assert-True (Test-Path -LiteralPath (Join-Path $startMenuDir 'Desinstalar Behemoth.lnk')) "Acceso directo Desinstalar Behemoth.lnk creado"

    # DryRun no debe modificar nada.
    $dry = Invoke-Captured -File (Join-Path $installDir 'uninstall.cmd') -Arguments @('-DryRun') -WorkDir $cwdSub
    Assert-True ($dry.Code -eq 0) "uninstall.cmd -DryRun termina con codigo 0"
    Assert-True ($dry.Output -match '\[DRY-RUN\]') "DryRun muestra acciones simuladas"
    Assert-True (Test-Path -LiteralPath (Join-Path $installDir 'behemoth.exe')) "DryRun conserva el binario"
    Assert-True (Test-Path -LiteralPath $uninstallKey) "DryRun conserva el registro de Aplicaciones"
    Assert-True (Test-Path -LiteralPath (Join-Path $startMenuDir 'Behemoth.lnk')) "DryRun conserva accesos directos"
    Assert-True (Test-Path -LiteralPath (Join-Path $homeDir '.behemoth\unbox.json')) "DryRun conserva estado del usuario"
    Assert-True (Test-Path -LiteralPath (Join-Path $cwdProject '.behemoth\logs\proyecto.log')) "DryRun conserva .behemoth del proyecto"
    Assert-True (Test-PathListContains -Raw (Get-UserPathInfo).Raw -Dir $installDir) "DryRun conserva el PATH"

    $un = Invoke-Captured -File (Join-Path $installDir 'uninstall.cmd') -Arguments @('-KeepDocker') -WorkDir $cwdSub
    Assert-True ($un.Code -eq 0) "Desinstalacion desde la copia instalada termina con codigo 0 (obtenido $($un.Code))"
    if ($un.Code -ne 0) { Write-Host $un.Output }
    Assert-True (-not ($un.Output -match '\[FAIL\]')) "Desinstalacion sin mensajes [FAIL]"
    Assert-True (Wait-PathGone -Path $installDir -Seconds 25) "Directorio de instalacion eliminado (incluida limpieza diferida)"
    Assert-True (-not (Test-Path -LiteralPath $uninstallKey)) "Registro de Aplicaciones eliminado"
    Assert-True (-not (Test-Path -LiteralPath $startMenuDir)) "Carpeta de accesos directos eliminada"
    Assert-UserPathRestored -Stage 'Ciclo 1'
    Assert-FixturesGone -Stage 'Ciclo 1'
    if ($TestDocker -and $dockerTestImage) {
      $keptImage = Invoke-Captured -File $dockerInfo -Arguments @('image', 'inspect', 'behemoth-room:local')
      Assert-True ($keptImage.Code -eq 0) "[-KeepDocker] Conserva la imagen behemoth-room:local"
      $keptCtr = Invoke-Captured -File $dockerInfo -Arguments @('ps', '-aq', '--filter', 'label=behemoth.room=true')
      Assert-True ($keptCtr.Code -eq 0 -and -not [string]::IsNullOrWhiteSpace($keptCtr.Output)) "[-KeepDocker] Conserva contenedores Docker de Behemoth"
    }

    # --- Ciclo 2: instalacion y desinstalacion con el uninstall.cmd del ZIP portable ---
    New-Fixtures
    $r2 = Invoke-Captured -File (Join-Path $pkgDir 'install.cmd') -WorkDir $pkgDir
    Assert-True ($r2.Code -eq 0) "Segunda instalacion portable correcta"
    Assert-True (Test-Path -LiteralPath (Join-Path $installDir 'behemoth.exe')) "Segunda instalacion crea el binario"
    Assert-True (Test-PathListContains -Raw (Get-UserPathInfo).Raw -Dir $installDir) "Segunda instalacion agrega el PATH"
    $un2 = Invoke-Captured -File (Join-Path $pkgDir 'uninstall.cmd') -Arguments @('-KeepDocker') -WorkDir $cwdSub
    Assert-True ($un2.Code -eq 0) "uninstall.cmd portable termina con codigo 0"
    Assert-True (Wait-PathGone -Path $installDir -Seconds 25) "uninstall.cmd portable elimina el directorio instalado"
    Assert-True (-not (Test-Path -LiteralPath $uninstallKey)) "uninstall.cmd portable elimina el registro de Aplicaciones"
    Assert-True (-not (Test-Path -LiteralPath $startMenuDir)) "uninstall.cmd portable elimina accesos directos"
    Assert-UserPathRestored -Stage 'Ciclo 2'
    Assert-FixturesGone -Stage 'Ciclo 2'

    if ($TestDocker -and $dockerTestImage) {
      # Tercer ciclo sin -KeepDocker: verifica la limpieza de contenedor e imagen.
      New-Fixtures
      $r3 = Invoke-Captured -File (Join-Path $pkgDir 'install.cmd') -WorkDir $pkgDir
      Assert-True ($r3.Code -eq 0) "Tercera instalacion portable correcta"
      $un3 = Invoke-Captured -File (Join-Path $pkgDir 'uninstall.cmd') -WorkDir $cwdSub
      Assert-True ($un3.Code -eq 0) "Tercera desinstalacion portable termina con codigo 0"
      Assert-True (Wait-PathGone -Path $installDir -Seconds 25) "Tercera desinstalacion elimina el directorio instalado"
      $imgAfter = Invoke-Captured -File $dockerInfo -Arguments @('image', 'inspect', 'behemoth-room:local')
      Assert-True ($imgAfter.Code -ne 0) "Imagen Docker behemoth-room:local eliminada"
      $ctrAfter = Invoke-Captured -File $dockerInfo -Arguments @('ps', '-aq', '--filter', 'label=behemoth.room=true')
      Assert-True ($ctrAfter.Code -eq 0 -and [string]::IsNullOrWhiteSpace($ctrAfter.Output)) "Contenedores Docker con label behemoth.room=true eliminados"
      Assert-UserPathRestored -Stage 'Ciclo 3'
      Assert-FixturesGone -Stage 'Ciclo 3'
    }
  }

  if (-not $SkipSetup) {
    $setup = [System.IO.Path]::GetFullPath($SetupPath)
    New-Fixtures
    $setupArgs = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /DIR=`"$installDir`""
    $p = Start-Process -FilePath $setup -ArgumentList $setupArgs -Wait -PassThru
    Assert-True ($p.ExitCode -eq 0) "Instalador Inno Setup termina con codigo 0 (obtenido $($p.ExitCode))"
    foreach ($f in @('behemoth.exe', 'uninstall.ps1', 'uninstall.cmd', 'INSTALACION.txt', 'LICENSE', 'unins000.exe')) {
      Assert-True (Test-Path -LiteralPath (Join-Path $installDir $f) -PathType Leaf) "[Inno] Instalado $f"
    }
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $installDir 'install.ps1'))) "[Inno] install.ps1 temporal no queda en la instalacion"
    $ver = Invoke-Captured -File (Join-Path $installDir 'behemoth.exe') -Arguments @('--version')
    Assert-True ($ver.Code -eq 0 -and $ver.Output -match '^behemoth\s+\S+') "[Inno] Binario responde --version"
    Assert-True (Test-PathListContains -Raw (Get-UserPathInfo).Raw -Dir $installDir) "[Inno] PATH del usuario contiene la carpeta instalada"
    Assert-True (Test-Path -LiteralPath $innoKey) "[Inno] Registro de Aplicaciones de Inno creado"
    Assert-True (Test-Path -LiteralPath (Join-Path $startMenuDir 'Behemoth.lnk')) "[Inno] Acceso directo Behemoth.lnk creado"
    Assert-True (Test-Path -LiteralPath (Join-Path $startMenuDir 'Desinstalar Behemoth.lnk')) "[Inno] Acceso directo Desinstalar Behemoth creado"

    $unins = Join-Path $installDir 'unins000.exe'
    $u = Start-Process -FilePath $unins -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait -PassThru
    Assert-True ($u.ExitCode -eq 0) "[Inno] Desinstalador termina con codigo 0 (obtenido $($u.ExitCode))"
    Assert-True (Wait-PathGone -Path $installDir -Seconds 25) "[Inno] Directorio de instalacion eliminado"
    Assert-True (-not (Test-Path -LiteralPath $innoKey)) "[Inno] Registro de Aplicaciones de Inno eliminado"
    Assert-True (-not (Test-Path -LiteralPath $uninstallKey)) "[Inno] Registro de Aplicaciones Behemoth ausente"
    Assert-True (-not (Test-Path -LiteralPath $startMenuDir)) "[Inno] Carpeta de accesos directos eliminada"
    Assert-UserPathRestored -Stage 'Inno'
    Assert-FixturesGone -Stage 'Inno'
  }

  $success = $true
} finally {
  # Restaurar entorno, PATH y Docker; limpiar restos de la prueba.
  foreach ($n in $envNames) {
    [Environment]::SetEnvironmentVariable($n, $savedEnv[$n], 'Process')
  }
  try { Restore-UserPath -Original $originalPath } catch { }
  try { Remove-TestRegistryKeys } catch { }
  if ($TestDocker -and $dockerInfo) {
    try { & $dockerInfo rm -f behemoth-smoke-room *> $null } catch { }
    try {
      if ($dockerTestImage) {
        if ($dockerOriginalExisted -and $dockerPreserved) {
          & $dockerInfo tag $dockerPreserveTag 'behemoth-room:local' *> $null
          & $dockerInfo image rm -f $dockerPreserveTag *> $null
        } else {
          & $dockerInfo image rm -f 'behemoth-room:local' *> $null
        }
      }
    } catch { }
  }
  if ($success -and -not $KeepSandbox) {
    try { Remove-Item -LiteralPath $sandbox -Recurse -Force -ErrorAction SilentlyContinue } catch { }
  } else {
    Write-Host "[INFO] Sandbox conservado para diagnostico: $sandbox"
  }
}

if ($success) {
  Write-Host "[OK] Prueba de humo Windows completada: $($script:Checks) comprobaciones superadas."
  exit 0
}
exit 1
