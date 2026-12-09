#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{8F5E3B4A-9D7C-4A2E-B61F-3C8A1E4D2F90}
AppName=cleanr
AppVersion={#AppVersion}
AppPublisher=Rodolfo Londero
AppPublisherURL=https://github.com/rodolfoplondero/cleanr
AppSupportURL=https://github.com/rodolfoplondero/cleanr/issues
DefaultDirName={localappdata}\Programs\cleanr
DefaultGroupName=cleanr
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
ChangesEnvironment=yes
CloseApplications=yes
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename=cleanr-setup-{#AppVersion}
UninstallDisplayIcon={app}\cleanr.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "addtopath"; Description: "Add cleanr to your user PATH (recommended for CLI and Win+R)"; GroupDescription: "Additional tasks:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\cleanr.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\cleanr"; Filename: "{app}\cleanr.exe"
Name: "{autodesktop}\cleanr"; Filename: "{app}\cleanr.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\cleanr.exe"; Description: "{cm:LaunchProgram,cleanr}"; Flags: nowait postinstall skipifsilent

[Code]
const
  EnvKey = 'Environment';

procedure EnvAddPath(Path: string);
var
  Paths: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths) then
    Paths := '';

  if Pos(';' + Uppercase(Path) + ';', ';' + Uppercase(Paths) + ';') > 0 then
    exit;

  if (Length(Paths) > 0) and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  Paths := Paths + Path;

  RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths);
end;

procedure EnvRemovePath(Path: string);
var
  Paths, UpperPaths, Target: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths) then
    exit;

  Target := Uppercase(Path);
  UpperPaths := ';' + Uppercase(Paths) + ';';
  P := Pos(';' + Target + ';', UpperPaths);
  if P = 0 then
    exit;

  Delete(Paths, P, Length(Path));
  while Pos(';;', Paths) > 0 do
    StringChangeEx(Paths, ';;', ';', True);
  if (Length(Paths) > 0) and (Paths[1] = ';') then
    Delete(Paths, 1, 1);
  if (Length(Paths) > 0) and (Paths[Length(Paths)] = ';') then
    Delete(Paths, Length(Paths), 1);

  RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    EnvAddPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    EnvRemovePath(ExpandConstant('{app}'));
end;
