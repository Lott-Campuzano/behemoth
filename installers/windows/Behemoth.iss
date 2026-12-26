; Instalador Inno Setup de Behemoth para Windows (por usuario, sin administrador).
; Compilar con:
;   ISCC.exe /DAppVersion=20.12.2026 /DSourceDir=<carpeta staged> /DOutputDir=<dist> Behemoth.iss
; El desinstalador de Windows (Configuracion > Aplicaciones o Inno) ejecuta
; uninstall.ps1 -InnoUninstall para borrar datos, PATH, Docker y .behemoth antes
; de que Inno elimine archivos, accesos directos y su propio recibo.

#ifndef AppVersion
  #define AppVersion "20.12.2026"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\.stage-windows\behemoth-20.12.2026-windows-x86_64"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{B7E9C2A4-3D61-4F58-9A0E-6C2D1F8B7A35}
AppName=Behemoth
AppVersion={#AppVersion}
AppVerName=Behemoth {#AppVersion}
AppPublisher=Lott-Campuzano
AppPublisherURL=https://github.com/Lott-Campuzano/behemoth
AppSupportURL=https://github.com/Lott-Campuzano/behemoth/issues
AppUpdatesURL=https://github.com/Lott-Campuzano/behemoth/releases
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=Behemoth
VersionInfoProductVersion={#AppVersion}.0
VersionInfoDescription=Instalador de Behemoth (sin Wrench)
VersionInfoCompany=Lott-Campuzano
VersionInfoCopyright=MIT License - Lott-Campuzano
DefaultDirName={localappdata}\Programs\Behemoth
DefaultGroupName=Behemoth
DisableProgramGroupPage=yes
DisableWelcomePage=no
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=behemoth-{#AppVersion}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesEnvironment=yes
CloseApplications=yes
UninstallDisplayName=Behemoth
UninstallDisplayIcon={app}\behemoth.exe

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Files]
Source: "{#SourceDir}\behemoth.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\uninstall.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\uninstall.cmd"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\INSTALACION.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; Solo se extrae temporalmente para registrar el PATH y verificar el binario.
Source: "{#SourceDir}\install.ps1"; Flags: dontcopy

[Icons]
Name: "{group}\Behemoth"; Filename: "{app}\behemoth.exe"; WorkingDir: "{userdocs}"; Comment: "Behemoth - CLI de pruebas, calidad y seguridad"
Name: "{group}\Desinstalar Behemoth"; Filename: "{uninstallexe}"; Comment: "Desinstalar Behemoth y eliminar todos sus rastros"

[Code]
function RunPowershellHidden(const ScriptFile, Params: string): Integer;
var
  ResultCode: Integer;
begin
  Result := -1;
  if not Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -ExecutionPolicy Bypass -File "' + ScriptFile + '" ' + Params,
    '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    Exit;
  Result := ResultCode;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Rc: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    ExtractTemporaryFile('install.ps1');
    Rc := RunPowershellHidden(
      ExpandConstant('{tmp}\install.ps1'),
      '-RegisterOnly -InstallDir "' + ExpandConstant('{app}') + '"');
    if Rc <> 0 then
      RaiseException('No se pudo registrar Behemoth en el PATH del usuario ni verificar el binario (codigo ' + IntToStr(Rc) + ').');
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Rc: Integer;
  ScriptFile: string;
begin
  if CurUninstallStep = usUninstall then
  begin
    ScriptFile := ExpandConstant('{app}\uninstall.ps1');
    if FileExists(ScriptFile) then
    begin
      Rc := RunPowershellHidden(ScriptFile, '-InnoUninstall -InstallDir "' + ExpandConstant('{app}') + '"');
      if Rc <> 0 then
        Log('La limpieza de datos de Behemoth devolvio codigo ' + IntToStr(Rc));
    end;
  end;
end;
