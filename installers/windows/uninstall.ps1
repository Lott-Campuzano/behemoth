#Requires -Version 5.1
# Desinstalador de Behemoth para Windows.
# Elimina binario, desinstalador, PATH, accesos directos, registro de
# Aplicaciones, estado del usuario, logs globales, temporales, Docker y
# directorios .behemoth de proyectos. Funciona con install.ps1 (ZIP) e Inno Setup.
[CmdletBinding()]
param(
  [string]$InstallDir = "",
  [switch]$DataOnly,
  [switch]$InnoUninstall,
  [switch]$KeepProjectData,
  [switch]$KeepDocker,
  [switch]$DryRun,
  [string[]]$SearchRoots = @()
)

$ErrorActionPreference = 'Continue'
$script:Failed = $false
$script:AppGuid = '{B7E9C2A4-3D61-4F58-9A0E-6C2D1F8B7A35}'
$script:ScriptPath = $MyInvocation.MyCommand.Path
$script:ScriptDir = Split-Path -Parent $script:ScriptPath
$script:PrunedDirs = @(
  'node_modules', '.git', 'target', 'vendor', 'dist', 'build', '.next', '.nuxt',
  '.cache', '.cargo', '.rustup', '.npm', '.nvm', '.gradle', '.m2', '.vscode',
  'AppData', 'Library', 'Windows', 'Program Files', 'Program Files (x86)',
  'ProgramData', 'Recovery', 'PerfLogs', 'MSOCache', '$Recycle.Bin',
  'System Volume Information', 'Application Data', 'Local Settings', 'Cookies',
  'NetHood', 'PrintHood', 'Recent', 'SendTo', 'Templates', 'Start Menu'
)

function Write-Ok([string]$Message) { Write-Host "[OK] $Message" }
function Write-Info([string]$Message) { Write-Host "[INFO] $Message" }
function Write-Dry([string]$Message) { Write-Host "[DRY-RUN] Se eliminaria: $Message" }
function Write-Warn([string]$Message) { Write-Host "[AVISO] $Message" }
function Write-Fail([string]$Message) {
  Write-Host "[FAIL] $Message"
  $script:Failed = $true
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

function Get-EnvAny {
  param([string]$Name)
  foreach ($scope in @('Process', 'User', 'Machine')) {
    $value = [Environment]::GetEnvironmentVariable($Name, $scope)
    if (-not [string]::IsNullOrWhiteSpace($value)) { return $value }
  }
  return ''
}

function Send-EnvironmentChanged {
  try {
    if (-not ('BehemothUninstall.NativeMethods' -as [type])) {
      Add-Type -Namespace 'BehemothUninstall' -Name 'NativeMethods' -MemberDefinition @'
[DllImport("user32.dll", SetLastError=true, CharSet=CharSet.Auto)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][BehemothUninstall.NativeMethods]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
  } catch { }
}

function Remove-PathSafe {
  param(
    [string]$Path,
    [string]$Label = ''
  )
  if ([string]::IsNullOrWhiteSpace($Path)) { return }
  if ([string]::IsNullOrWhiteSpace($Label)) { $Label = $Path }
  $p = $Path.Trim().TrimEnd('\', '/')
  if ($p -eq '' -or $p -match '^[A-Za-z]:$' -or $p -eq '/') {
    Write-Fail "Ruta rechazada por seguridad: '$Path'"
    return
  }
  try {
    $full = [System.IO.Path]::GetFullPath($p).TrimEnd('\', '/')
  } catch {
    Write-Fail "Ruta invalida rechazada: $Label"
    return
  }
  $protected = @($env:USERPROFILE, $env:LOCALAPPDATA, $env:APPDATA, $env:SystemRoot, $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData)
  foreach ($guard in $protected) {
    if (-not [string]::IsNullOrWhiteSpace($guard)) {
      $g = $guard.Trim().TrimEnd('\', '/')
      if ($full -ieq $g) {
        Write-Fail "Ruta protegida rechazada: $Label"
        return
      }
    }
  }
  $root = [System.IO.Path]::GetPathRoot($full)
  if ($root) {
    $root = $root.TrimEnd('\', '/')
    if ($full -ieq $root) {
      Write-Fail "Ruta raiz rechazada: $Label"
      return
    }
  }
  if (-not (Test-Path -LiteralPath $full)) { return }
  if ($DryRun) {
    Write-Dry $Label
    return
  }
  try {
    Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction Stop
    if (Test-Path -LiteralPath $full) {
      Write-Fail "No se pudo eliminar por completo: $Label"
    } else {
      Write-Ok "Eliminado: $Label"
    }
  } catch {
    Write-Fail "No se pudo eliminar $Label : $($_.Exception.Message)"
  }
}

function Stop-BehemothProcesses {
  if ($DryRun) { return }
  $procs = @(Get-Process -Name 'behemoth' -ErrorAction SilentlyContinue)
  if ($procs.Count -eq 0) { return }
  foreach ($proc in $procs) {
    try {
      $proc.Stop()
      [void]$proc.WaitForExit(3000)
      Write-Ok "Proceso Behemoth detenido (PID $($proc.Id))"
    } catch { }
  }
}

function Get-TargetDocsCandidates {
  $list = New-Object System.Collections.Generic.List[string]
  $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
  $add = {
    param([string]$Path)
    if (-not [string]::IsNullOrWhiteSpace($Path)) {
      $clean = $Path.Trim().TrimEnd('\', '/')
      if ($clean -and $seen.Add($clean)) { [void]$list.Add($clean) }
    }
  }
  if ($env:OneDrive) {
    & $add (Join-Path $env:OneDrive 'Documents')
    & $add (Join-Path $env:OneDrive 'Documentos')
  }
  if ($env:USERPROFILE) {
    & $add (Join-Path $env:USERPROFILE 'OneDrive\Documents')
    & $add (Join-Path $env:USERPROFILE 'OneDrive\Documentos')
    & $add (Join-Path $env:USERPROFILE 'Documents')
    & $add (Join-Path $env:USERPROFILE 'Documentos')
  }
  try {
    $myDocs = [Environment]::GetFolderPath('MyDocuments')
    if ($myDocs) { & $add $myDocs }
  } catch { }
  return $list.ToArray()
}

function Get-UserPathRaw {
  $result = [pscustomobject]@{
    Raw = $null
    Kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
  }
  $key = $null
  try {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $false)
    if ($null -ne $key) {
      $val = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
      if ($null -ne $val) {
        $result.Raw = [string]$val
        try {
          $k = $key.GetValueKind('Path')
          if ($k -eq [Microsoft.Win32.RegistryValueKind]::String -or $k -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) {
            $result.Kind = $k
          }
        } catch { }
      }
    }
  } catch { } finally {
    if ($null -ne $key) { $key.Close() }
  }
  return $result
}

function Remove-UserPathEntry {
  param([string]$Dir)
  if ([string]::IsNullOrWhiteSpace($Dir)) { return }
  $target = ConvertTo-NormalizedDir $Dir
  if (-not $target) { return }

  $info = Get-UserPathRaw
  if ($null -eq $info.Raw) { return }
  $entriesToRemove = 0
  foreach ($part in @($info.Raw -split ';')) {
    if ($part -eq '') { continue }
    if ((ConvertTo-NormalizedDir $part) -eq $target) { $entriesToRemove += 1 }
  }
  if ($entriesToRemove -eq 0) { return }

  if ($DryRun) {
    Write-Host "[DRY-RUN] Se quitaria del PATH del usuario: $Dir"
    return
  }

  $key = $null
  try {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    if ($null -eq $key) { throw 'no se pudo abrir HKCU\Environment' }
    $fresh = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    if ($null -eq $fresh) { return }
    $kept = New-Object System.Collections.Generic.List[string]
    foreach ($part in @(([string]$fresh) -split ';')) {
      if ($part -ne '' -and (ConvertTo-NormalizedDir $part) -eq $target) { continue }
      # Conservar los segmentos vacios para restaurar el PATH original exacto.
      [void]$kept.Add($part)
    }
    if ($kept.Count -eq 0) {
      $key.DeleteValue('Path', $false)
    } else {
      $key.SetValue('Path', ($kept -join ';'), $info.Kind)
    }
    Write-Ok "PATH del usuario actualizado (sin $Dir)"
    Send-EnvironmentChanged
  } catch {
    Write-Fail "No se pudo limpiar el PATH del usuario: $($_.Exception.Message)"
  } finally {
    if ($null -ne $key) { $key.Close() }
  }
}

function Remove-CustomStateDir {
  param(
    [string]$Path,
    [string]$Label
  )
  if ([string]::IsNullOrWhiteSpace($Path)) { return }
  $clean = $Path.Trim()
  $leaf = Split-Path -Leaf ($clean.TrimEnd('\', '/'))
  if ($leaf -match 'behemoth') {
    Remove-PathSafe -Path $clean -Label $Label
    return
  }
  $known = @('unbox.json', 'unbox.log')
  foreach ($name in $known) {
    $candidate = Join-Path $clean $name
    if (Test-Path -LiteralPath $candidate) {
      Remove-PathSafe -Path $candidate -Label $candidate
    }
  }
  if (Test-Path -LiteralPath $clean -PathType Container) {
    if ($DryRun) {
      $left = @(Get-ChildItem -LiteralPath $clean -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -notin $known })
      if ($left.Count -eq 0) {
        Write-Host "[DRY-RUN] Se eliminaria (si queda vacio): $Label"
      }
    } else {
      $left = @(Get-ChildItem -LiteralPath $clean -Force -ErrorAction SilentlyContinue)
      if ($left.Count -eq 0) {
        Remove-PathSafe -Path $clean -Label $Label
      }
    }
  }
}

function Remove-GlobalLogs {
  $customLogs = Get-EnvAny 'BEHEMOTH_GLOBAL_LOGS_DIR'
  if (-not [string]::IsNullOrWhiteSpace($customLogs)) {
    $cleanLogs = $customLogs.Trim().TrimEnd('\', '/')
    Remove-PathSafe -Path $cleanLogs -Label "$cleanLogs (BEHEMOTH_GLOBAL_LOGS_DIR)"
    try {
      $parent = Split-Path -Parent $cleanLogs
      if ($parent -and ((Split-Path -Leaf $parent) -ieq 'behemoth') -and (Test-Path -LiteralPath $parent -PathType Container)) {
        if ($DryRun) {
          $left = @(Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue | Where-Object { (ConvertTo-NormalizedDir $_.FullName) -ne (ConvertTo-NormalizedDir $cleanLogs) })
          if ($left.Count -eq 0) { Write-Host "[DRY-RUN] Se eliminaria (si queda vacio): $parent" }
        } else {
          $left = @(Get-ChildItem -LiteralPath $parent -Force -ErrorAction SilentlyContinue)
          if ($left.Count -eq 0) { Remove-PathSafe -Path $parent -Label $parent }
        }
      }
    } catch { }
  }

  foreach ($doc in (Get-TargetDocsCandidates)) {
    $base = Join-Path $doc 'Behemoth'
    $logs = Join-Path $base 'logs'
    $hasLogs = Test-Path -LiteralPath $logs
    if ($hasLogs) {
      Remove-PathSafe -Path $logs -Label $logs
    }
    if (Test-Path -LiteralPath $base -PathType Container) {
      if ($DryRun) {
        if ($hasLogs) {
          $nonLogs = @(Get-ChildItem -LiteralPath $base -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -ine 'logs' })
          if ($nonLogs.Count -eq 0) { Write-Host "[DRY-RUN] Se eliminaria (si queda vacio): $base" }
        } else {
          $entries = @(Get-ChildItem -LiteralPath $base -Force -ErrorAction SilentlyContinue)
          if ($entries.Count -eq 0) { Write-Dry $base }
        }
      } else {
        $left = @(Get-ChildItem -LiteralPath $base -Force -ErrorAction SilentlyContinue)
        if ($left.Count -eq 0) {
          Remove-PathSafe -Path $base -Label $base
        }
      }
    }
  }
}

function Remove-Data {
  if ($env:USERPROFILE) {
    Remove-PathSafe -Path (Join-Path $env:USERPROFILE '.behemoth') -Label "%USERPROFILE%\.behemoth"
  }

  $customHome = Get-EnvAny 'BEHEMOTH_HOME'
  if (-not [string]::IsNullOrWhiteSpace($customHome)) {
    $cleanHome = $customHome.Trim()
    $defaultHome = ''
    if ($env:USERPROFILE) { $defaultHome = Join-Path $env:USERPROFILE '.behemoth' }
    if ((ConvertTo-NormalizedDir $cleanHome) -ne (ConvertTo-NormalizedDir $defaultHome)) {
      Remove-CustomStateDir -Path $cleanHome -Label "$cleanHome (BEHEMOTH_HOME)"
    }
  }

  # Alertas de IA fuera de proyecto y estado XDG.
  if ($env:LOCALAPPDATA) {
    $aiDir = Join-Path $env:LOCALAPPDATA 'behemoth'
    Remove-PathSafe -Path $aiDir -Label "%LOCALAPPDATA%\behemoth"
  }
  $xdgState = Get-EnvAny 'XDG_STATE_HOME'
  if (-not [string]::IsNullOrWhiteSpace($xdgState)) {
    $xdgDir = Join-Path $xdgState.Trim() 'behemoth'
    Remove-PathSafe -Path $xdgDir -Label $xdgDir
  }
  if ($env:USERPROFILE) {
    $xdgDefault = Join-Path $env:USERPROFILE '.local\state\behemoth'
    Remove-PathSafe -Path $xdgDefault -Label "%USERPROFILE%\.local\state\behemoth"
  }

  Remove-GlobalLogs

  # Temporales propios: %TEMP%\behemoth y %TEMP%\behemoth-*
  $tempRoots = New-Object System.Collections.Generic.List[string]
  $tempSeen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
  $addTemp = {
    param([string]$Path)
    if (-not [string]::IsNullOrWhiteSpace($Path)) {
      try { $full = [System.IO.Path]::GetFullPath($Path).TrimEnd('\', '/') } catch { return }
      if ($full -and $tempSeen.Add($full)) { [void]$tempRoots.Add($full) }
    }
  }
  try { & $addTemp ([System.IO.Path]::GetTempPath()) } catch { }
  & $addTemp $env:TEMP
  & $addTemp $env:TMP
  foreach ($tmp in $tempRoots) {
    if (-not (Test-Path -LiteralPath $tmp -PathType Container)) { continue }
    $tempBehemoth = Join-Path $tmp 'behemoth'
    if (Test-Path -LiteralPath $tempBehemoth) {
      Remove-PathSafe -Path $tempBehemoth -Label "$tempBehemoth (temporal)"
    }
    $children = @(Get-ChildItem -LiteralPath $tmp -Force -ErrorAction SilentlyContinue | Where-Object {
      $_.Name -ine 'behemoth' -and $_.Name -like 'behemoth-*'
    })
    foreach ($child in $children) {
      Remove-PathSafe -Path $child.FullName -Label "$($child.FullName) (temporal)"
    }
  }
}

function Remove-DockerResources {
  if ($KeepDocker) {
    Write-Info "Recursos Docker de Behemoth conservados (-KeepDocker)"
    return
  }
  $dockerCmd = Get-Command docker.exe -ErrorAction SilentlyContinue
  if (-not $dockerCmd) { $dockerCmd = Get-Command docker -ErrorAction SilentlyContinue }
  if (-not $dockerCmd) { return }
  if ($DryRun) {
    Write-Host "[DRY-RUN] Se eliminarian contenedores Docker con label behemoth.room=true e imagen behemoth-room:local (si Docker esta activo)"
    return
  }
  $docker = $dockerCmd.Source
  & $docker info *> $null
  if ($LASTEXITCODE -ne 0) { return }

  $ids = @(& $docker ps -aq --filter 'label=behemoth.room=true' 2>$null)
  if ($LASTEXITCODE -eq 0 -and $ids.Count -gt 0) {
    $removed = 0
    foreach ($id in $ids) {
      $cid = ([string]$id).Trim()
      if (-not $cid) { continue }
      & $docker rm -f $cid *> $null
      if ($LASTEXITCODE -eq 0) { $removed += 1 }
    }
    if ($removed -gt 0) { Write-Ok "Contenedores Docker de Behemoth eliminados: $removed" }
    else { Write-Warn "No se pudieron eliminar los contenedores Docker de Behemoth" }
  }

  & $docker image inspect behemoth-room:local *> $null
  if ($LASTEXITCODE -eq 0) {
    & $docker image rm -f behemoth-room:local *> $null
    if ($LASTEXITCODE -eq 0) { Write-Ok "Imagen Docker eliminada: behemoth-room:local" }
    else { Write-Warn "No se pudo eliminar la imagen Docker behemoth-room:local" }
  }
}

function Find-BehemothProjectDirs {
  param(
    [string]$Dir,
    [int]$Depth = 0
  )
  if ($Depth -gt 32) { return }
  $subDirs = $null
  try {
    $subDirs = [System.IO.Directory]::GetDirectories($Dir)
  } catch {
    return
  }
  foreach ($sub in $subDirs) {
    try {
      $attrs = [System.IO.File]::GetAttributes($sub)
      if (($attrs -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
    } catch { continue }
    $name = [System.IO.Path]::GetFileName($sub)
    if ($name -ieq '.behemoth') {
      Remove-PathSafe -Path $sub -Label "datos de proyecto $sub"
      continue
    }
    if ($script:PrunedDirs -contains $name) { continue }
    Find-BehemothProjectDirs -Dir $sub -Depth ($Depth + 1)
  }
}

function Remove-ProjectData {
  if ($KeepProjectData) {
    Write-Info "Datos .behemoth de proyectos conservados (-KeepProjectData)"
    return
  }

  try {
    $cur = (Get-Location).Path
    while ($cur) {
      $cand = Join-Path $cur '.behemoth'
      if (Test-Path -LiteralPath $cand) {
        Remove-PathSafe -Path $cand -Label "datos de proyecto $cand"
      }
      $parent = Split-Path -Parent $cur
      if ([string]::IsNullOrEmpty($parent) -or $parent -eq $cur) { break }
      $cur = $parent
    }
  } catch { }

  $roots = New-Object System.Collections.Generic.List[string]
  $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
  $addRoot = {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path)) { return }
    try {
      $full = [System.IO.Path]::GetFullPath($Path.Trim()).TrimEnd('\', '/')
    } catch { return }
    if ($full -and $seen.Add($full)) { [void]$roots.Add($full) }
  }
  if ($env:USERPROFILE) { & $addRoot $env:USERPROFILE }
  foreach ($root in $SearchRoots) { & $addRoot $root }

  foreach ($root in $roots) {
    if (Test-Path -LiteralPath $root -PathType Container) {
      Find-BehemothProjectDirs -Dir $root -Depth 0
    }
  }
}

function Remove-InstallRegistryEntries {
  param([switch]$SkipInnoKey)
  $uninstallKeyPath = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
  $names = @('Behemoth')
  if (-not $SkipInnoKey) { $names += ($script:AppGuid + '_is1') }

  $base = $null
  try {
    $writable = -not $DryRun
    $base = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($uninstallKeyPath, $writable)
    if ($null -eq $base) { return }
    foreach ($name in $names) {
      $sub = $null
      try { $sub = $base.OpenSubKey($name) } catch { }
      if ($null -eq $sub) { continue }
      $sub.Close()
      $sub = $null
      if ($DryRun) {
        Write-Host "[DRY-RUN] Se eliminaria la clave de Aplicaciones: $name"
        continue
      }
      try {
        $base.DeleteSubKeyTree($name, $false)
        Write-Ok "Registro de Aplicaciones eliminado: $name"
      } catch {
        Write-Fail "No se pudo eliminar la clave de Aplicaciones $name : $($_.Exception.Message)"
      }
    }
  } catch {
    Write-Fail "No se pudo abrir el registro de Aplicaciones: $($_.Exception.Message)"
  } finally {
    if ($null -ne $base) { $base.Close() }
  }
}

function Remove-StartMenuShortcuts {
  if ([string]::IsNullOrWhiteSpace($env:APPDATA)) { return }
  $startDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Behemoth'
  Remove-PathSafe -Path $startDir -Label $startDir
}

function Remove-InstallDirectory {
  param([string]$Dir)
  if ([string]::IsNullOrWhiteSpace($Dir)) { return }
  if (-not (Test-Path -LiteralPath $Dir)) { return }
  if ($DryRun) {
    Write-Host "[DRY-RUN] Se eliminaria el directorio de instalacion: $Dir"
    return
  }
  try {
    $full = [System.IO.Path]::GetFullPath($Dir).TrimEnd('\', '/')
  } catch {
    Write-Fail "Ruta de instalacion invalida: $Dir"
    return
  }
  $protected = @($env:USERPROFILE, $env:LOCALAPPDATA, $env:APPDATA, $env:SystemRoot, $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:ProgramData)
  foreach ($guard in $protected) {
    if (-not [string]::IsNullOrWhiteSpace($guard)) {
      if ($full -ieq $guard.Trim().TrimEnd('\', '/')) {
        Write-Fail "Se rechaza eliminar una carpeta del sistema o del perfil: $full"
        return
      }
    }
  }
  if ($full -match '^[A-Za-z]:$' -or $full -eq '') {
    Write-Fail "Se rechaza eliminar una raiz de disco: $full"
    return
  }

  $runningFromInstall = $false
  if ($script:ScriptDir) {
    try {
      $runningFromInstall = ([System.IO.Path]::GetFullPath($script:ScriptDir).TrimEnd('\', '/') -ieq $full)
    } catch { }
  }

  $scheduleDeferred = {
    try {
      $cleanup = 'ping -n 4 127.0.0.1 >nul & rmdir /s /q "' + $full + '"'
      $psi = New-Object System.Diagnostics.ProcessStartInfo
      $psi.FileName = $env:ComSpec
      $psi.Arguments = '/d /s /c "' + $cleanup + '"'
      $psi.WorkingDirectory = [System.IO.Path]::GetTempPath()
      $psi.UseShellExecute = $false
      $psi.CreateNoWindow = $true
      $psi.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Hidden
      [void][System.Diagnostics.Process]::Start($psi)
      Write-Ok "Limpieza diferida programada para $full"
    } catch {
      Write-Fail "No se pudo programar la limpieza de $full : $($_.Exception.Message)"
    }
  }

  if ($runningFromInstall) {
    & $scheduleDeferred
    return
  }

  try {
    Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction Stop
    if (Test-Path -LiteralPath $full) {
      & $scheduleDeferred
    } else {
      Write-Ok "Directorio de instalacion eliminado: $full"
    }
  } catch {
    & $scheduleDeferred
  }
}

# Resolver el directorio de instalacion objetivo.
if (-not [string]::IsNullOrWhiteSpace($InstallDir)) {
  try {
    $InstallDir = [System.IO.Path]::GetFullPath($InstallDir.Trim()).TrimEnd('\', '/')
  } catch {
    Write-Fail "Ruta de instalacion invalida: $InstallDir"
    exit 1
  }
} else {
  $defaultInstallDir = ''
  if ($env:LOCALAPPDATA) { $defaultInstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Behemoth' }
  if ($InnoUninstall -or $DataOnly) {
    $InstallDir = $defaultInstallDir
  } elseif ($script:ScriptDir -and (Test-Path -LiteralPath (Join-Path $script:ScriptDir 'install.ps1') -PathType Leaf)) {
    # Paquete portable extraido: desinstala la instalacion por defecto.
    $InstallDir = $defaultInstallDir
  } else {
    # Copia instalada: el propio directorio del desinstalador.
    $InstallDir = $script:ScriptDir
  }
}
if ([string]::IsNullOrWhiteSpace($InstallDir)) {
  Write-Fail "No se pudo determinar el directorio de instalacion"
  exit 1
}

Stop-BehemothProcesses
Remove-Data
Remove-ProjectData
Remove-DockerResources

if (-not $DataOnly) {
  Remove-UserPathEntry -Dir $InstallDir
  Remove-InstallRegistryEntries -SkipInnoKey:$InnoUninstall
  if (-not $InnoUninstall) {
    Remove-StartMenuShortcuts
    Remove-InstallDirectory -Dir $InstallDir
  }
}

if ($DataOnly) {
  if ($script:Failed) {
    Write-Host "[FAIL] La limpieza de datos de Behemoth termino con errores."
    exit 1
  }
  Write-Ok "Datos de Behemoth eliminados."
  exit 0
}

if ($DryRun) {
  Write-Host "[OK] Simulacion completada. No se modifico nada."
  exit 0
}
if ($script:Failed) {
  Write-Host "[FAIL] La desinstalacion termino con errores. Revisa los mensajes anteriores."
  exit 1
}
Write-Host "[OK] Behemoth desinstalado sin rastros."
exit 0
