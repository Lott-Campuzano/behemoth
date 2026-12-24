#Requires -Version 5.1
# Instalador de Behemoth para Windows (sin Wrench).
# Copia el binario release, el desinstalador y la documentacion; agrega la
# carpeta al PATH del usuario, crea accesos directos en el menu Inicio y
# registra Behemoth en Configuracion > Aplicaciones.
# Con -RegisterOnly solo registra el PATH y verifica el binario ya copiado
# (lo usa el instalador Inno Setup).
[CmdletBinding()]
param(
  [string]$InstallDir = "",
  [switch]$RegisterOnly,
  [switch]$NoPath,
  [switch]$NoShortcuts
)

$ErrorActionPreference = 'Stop'
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path

function Write-Info([string]$Message) { Write-Host "[INFO] $Message" }
function Fail([string]$Message) {
  Write-Host "[FAIL] $Message"
  exit 1
}

function Invoke-NativeVersion {
  param([string]$Exe)
  $old = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $out = & $Exe --version 2>&1 | Out-String
    $code = $LASTEXITCODE
  } catch {
    $out = ''
    $code = 1
  } finally {
    $ErrorActionPreference = $old
  }
  return @{ Code = $code; Text = $out.Trim() }
}

function ConvertTo-NormalizedDir {
  param([string]$Path)
  if ($null -eq $Path) { return '' }
  $v = $Path.Trim().Trim('"').Trim()
  if ($v -eq '') { return '' }
  try { $v = [Environment]::ExpandEnvironmentVariables($v) } catch { }
  try { $v = [System.IO.Path]::GetFullPath($v) } catch { }
  return $v.TrimEnd('\', '/').ToLowerInvariant()
}

function Send-EnvironmentChanged {
  try {
    if (-not ('BehemothInstall.NativeMethods' -as [type])) {
      Add-Type -Namespace 'BehemothInstall' -Name 'NativeMethods' -MemberDefinition @'
[DllImport("user32.dll", SetLastError=true, CharSet=CharSet.Auto)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][BehemothInstall.NativeMethods]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
  } catch { }
}

function Add-UserPathEntry {
  param([string]$Dir)
  $targetNorm = ConvertTo-NormalizedDir $Dir
  if (-not $targetNorm) { return }

  $raw = $null
  $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
  $key = $null
  try {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
    if ($null -ne $key) {
      $value = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
      if ($null -ne $value) {
        $raw = [string]$value
        try {
          $existingKind = $key.GetValueKind('Path')
          if ($existingKind -eq [Microsoft.Win32.RegistryValueKind]::String -or $existingKind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) {
            $kind = $existingKind
          }
        } catch { }
      }
    }
  } catch { } finally {
    if ($null -ne $key) { $key.Close() }
  }

  if ($null -ne $raw) {
    foreach ($part in @($raw -split ';')) {
      if ((ConvertTo-NormalizedDir $part) -eq $targetNorm) {
        Write-Info "$Dir ya estaba en el PATH del usuario"
        return
      }
    }
  }

  $key = $null
  try {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    if ($null -eq $key) { throw 'no se pudo abrir HKCU\Environment' }
    $newRaw = $Dir
    if ($null -ne $raw -and $raw -ne '') {
      # Conservar el valor original byte a byte (incluidos ';' finales o vacios)
      # para que la desinstalacion pueda restaurar el PATH exactamente.
      $newRaw = $raw + ';' + $Dir
    }
    $key.SetValue('Path', $newRaw, $kind)
    Write-Host "[OK] $Dir agregado al PATH del usuario"
  } catch {
    Fail "No se pudo agregar $Dir al PATH del usuario: $($_.Exception.Message)"
  } finally {
    if ($null -ne $key) { $key.Close() }
  }
  Send-EnvironmentChanged
}

function New-Shortcut {
  param(
    [string]$LinkPath,
    [string]$TargetPath,
    [string]$WorkingDirectory = '',
    [string]$Description = '',
    [string]$IconLocation = ''
  )
  $parent = Split-Path -Parent $LinkPath
  if (-not (Test-Path -LiteralPath $parent)) {
    New-Item -ItemType Directory -Path $parent -Force | Out-Null
  }
  $shell = New-Object -ComObject WScript.Shell
  $shortcut = $shell.CreateShortcut($LinkPath)
  $shortcut.TargetPath = $TargetPath
  if ($WorkingDirectory) { $shortcut.WorkingDirectory = $WorkingDirectory }
  if ($Description) { $shortcut.Description = $Description }
  if ($IconLocation) { $shortcut.IconLocation = $IconLocation }
  $shortcut.Save()
}

if ([string]::IsNullOrWhiteSpace($InstallDir)) {
  if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    Fail "LOCALAPPDATA no esta definido; no se puede elegir la carpeta de instalacion"
  }
  $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Behemoth'
}
try {
  $InstallDir = [System.IO.Path]::GetFullPath($InstallDir).TrimEnd('\', '/')
} catch {
  Fail "Ruta de instalacion invalida: $InstallDir"
}
if ($InstallDir -eq '' -or $InstallDir -match '^[A-Za-z]:$' -or $InstallDir -eq '\') {
  Fail "Ruta de instalacion rechazada por seguridad: $InstallDir"
}

$sourceExe = Join-Path $scriptDir 'behemoth.exe'
$destExe = Join-Path $InstallDir 'behemoth.exe'

if (-not $RegisterOnly) {
  foreach ($required in @('behemoth.exe', 'uninstall.ps1', 'uninstall.cmd')) {
    if (-not (Test-Path -LiteralPath (Join-Path $scriptDir $required) -PathType Leaf)) {
      Fail "Falta el archivo requerido junto a install.ps1: $required"
    }
  }

  try {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
  } catch {
    Fail "No se pudo crear la carpeta de instalacion $InstallDir : $($_.Exception.Message)"
  }

  $files = @('behemoth.exe', 'uninstall.ps1', 'uninstall.cmd', 'INSTALACION.txt', 'LICENSE')
  foreach ($name in $files) {
    $source = Join-Path $scriptDir $name
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
      if ($name -eq 'INSTALACION.txt' -or $name -eq 'LICENSE') { continue }
      Fail "Falta el archivo requerido: $source"
    }
    $target = Join-Path $InstallDir $name
    try {
      $same = ([System.IO.Path]::GetFullPath($source) -ieq [System.IO.Path]::GetFullPath($target))
    } catch {
      $same = $false
    }
    if ($same) { continue }
    try {
      Copy-Item -LiteralPath $source -Destination $target -Force -ErrorAction Stop
    } catch {
      Fail "No se pudo copiar $name a $InstallDir (cierra Behemoth si esta en ejecucion): $($_.Exception.Message)"
    }
  }
  Write-Host "[OK] Archivos instalados en $InstallDir"
}

if (-not (Test-Path -LiteralPath $destExe -PathType Leaf)) {
  Fail "No se encontro el binario instalado: $destExe"
}
$versionResult = Invoke-NativeVersion $destExe
if ($versionResult.Code -ne 0 -or $versionResult.Text -notmatch 'behemoth\s+(\S+)') {
  Fail "El binario instalado no respondio --version correctamente (codigo $($versionResult.Code)): $($versionResult.Text)"
}
$appVersion = $Matches[1]

if (-not $NoPath) {
  Add-UserPathEntry -Dir $InstallDir
}

if ($RegisterOnly) {
  Write-Host "[OK] Behemoth $appVersion verificado en $destExe"
  exit 0
}

if (-not $NoShortcuts) {
  if ([string]::IsNullOrWhiteSpace($env:APPDATA)) {
    Write-Host "[AVISO] APPDATA no esta definido; se omiten los accesos directos del menu Inicio"
  } else {
    $programsDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    $startDir = Join-Path $programsDir 'Behemoth'
    $workDir = $env:USERPROFILE
    if ([string]::IsNullOrWhiteSpace($workDir)) { $workDir = $InstallDir }
    try {
      New-Shortcut -LinkPath (Join-Path $startDir 'Behemoth.lnk') -TargetPath $destExe -WorkingDirectory $workDir -Description "Behemoth $appVersion - CLI de pruebas, calidad y seguridad" -IconLocation "$destExe,0"
      New-Shortcut -LinkPath (Join-Path $startDir 'Desinstalar Behemoth.lnk') -TargetPath (Join-Path $InstallDir 'uninstall.cmd') -WorkingDirectory $InstallDir -Description 'Desinstalar Behemoth y eliminar todos sus rastros'
      Write-Host "[OK] Accesos directos creados en $startDir"
    } catch {
      Fail "No se pudieron crear los accesos directos del menu Inicio: $($_.Exception.Message)"
    }
  }
}

try {
  $regPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Behemoth'
  New-Item -Path $regPath -Force | Out-Null
  $psExe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
  $uninstallString = "`"$psExe`" -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`" -InstallDir `"$InstallDir`""
  $totalBytes = 0L
  foreach ($name in @('behemoth.exe', 'uninstall.ps1', 'uninstall.cmd', 'INSTALACION.txt', 'LICENSE')) {
    $f = Join-Path $InstallDir $name
    if (Test-Path -LiteralPath $f -PathType Leaf) {
      try { $totalBytes += (Get-Item -LiteralPath $f).Length } catch { }
    }
  }
  $sizeKb = [int][Math]::Ceiling($totalBytes / 1024.0)
  if ($sizeKb -lt 1) { $sizeKb = 1 }

  $stringValues = [ordered]@{
    DisplayName = 'Behemoth'
    DisplayVersion = $appVersion
    Publisher = 'Lott-Campuzano'
    InstallLocation = $InstallDir
    DisplayIcon = $destExe
    UninstallString = $uninstallString
    InstallDate = (Get-Date -Format 'yyyyMMdd')
    URLInfoAbout = 'https://github.com/Lott-Campuzano/behemoth'
  }
  foreach ($keyName in $stringValues.Keys) {
    Set-ItemProperty -Path $regPath -Name $keyName -Value $stringValues[$keyName] -Type String
  }
  foreach ($dwordName in @('NoModify', 'NoRepair')) {
    Set-ItemProperty -Path $regPath -Name $dwordName -Value 1 -Type DWord
  }
  Set-ItemProperty -Path $regPath -Name 'EstimatedSize' -Value $sizeKb -Type DWord
  Write-Host "[OK] Behemoth registrado en Configuracion > Aplicaciones"
} catch {
  Fail "No se pudo registrar Behemoth en Aplicaciones: $($_.Exception.Message)"
}

Write-Host ''
Write-Host "Behemoth $appVersion instalado en $InstallDir"
Write-Host ''
Write-Host 'Desinstalacion completa (elimina binario, PATH, accesos directos, registro,'
Write-Host 'estado, logs, temporales, Docker de Behemoth y .behemoth de proyectos):'
Write-Host "  $InstallDir\uninstall.cmd"
Write-Host '  o Configuracion > Aplicaciones > Behemoth'
Write-Host '  o el acceso directo "Desinstalar Behemoth" del menu Inicio'
Write-Host 'Opciones: -DryRun, -KeepProjectData, -KeepDocker, -SearchRoots <rutas>.'
Write-Host ''
Write-Host 'Abre una terminal NUEVA y comprueba:'
Write-Host '  behemoth --version'
Write-Host '  behemoth -unbox -nd    # No tienes Docker: lo instala y crea la room'
Write-Host '  behemoth -unbox -hd    # Ya tienes Docker: descarga la imagen y crea la room'
exit 0
