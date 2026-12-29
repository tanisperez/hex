; Inno Setup 6 script for Hex. Compile with ISCC, defines on the command line:
;   ISCC.exe /DAppVersion=0.1.0-rc.1 /DSourceExe=C:\path\hex.exe /DOutputDir=C:\out hex.iss
;   AppVersion  full version, may carry a pre-release suffix (X.Y.Z or X.Y.Z-rc.1)
;   SourceExe   path to the release hex.exe
;   OutputDir   folder for hex-<version>-windows-x86_64-setup.exe (default: .\Output)
; The LICENSE and the icon are found relative to this file (repo root and crates/hex-app).

#ifndef AppVersion
  #error Pass /DAppVersion=<version>
#endif
#ifndef SourceExe
  #error Pass /DSourceExe=<path to hex.exe>
#endif
#ifndef OutputDir
  #define OutputDir "Output"
#endif

; VersionInfoVersion must be numeric: keep X.Y.Z, drop any "-prerelease", append ".0".
#define NumericVersion Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)

#define AppName "Hex"
#define AppExe "hex.exe"
#define AppId "codes.tanis.hex"
#define Publisher "Estanislao Pérez Nartallo"
#define AppURL "https://github.com/tanisperez/hex"

[Setup]
; Never change this GUID, it identifies the installed app for upgrades and the uninstaller.
; The doubled brace is Inno's escape for a literal one.
AppId={{9AAA1B5E-DC83-4D9A-BABE-92ECD77B6B7C}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#Publisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}
AppUpdatesURL={#AppURL}
VersionInfoVersion={#NumericVersion}.0
VersionInfoProductVersion={#NumericVersion}.0
VersionInfoCompany={#Publisher}
VersionInfoDescription={#AppName} setup
VersionInfoProductName={#AppName}
; Per user install, no UAC.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; The updater runs the installer silently while Hex may be open: close it through the
; Restart Manager, never ask for a reboot, and relaunch from [Run].
CloseApplications=yes
RestartApplications=no
; Explorer and the open terminals read the "Open with" lists and the PATH again.
ChangesAssociations=yes
ChangesEnvironment=yes
SetupIconFile=..\..\crates\hex-app\assets\hex.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
OutputDir={#OutputDir}
OutputBaseFilename=hex-{#AppVersion}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

; Galician has no official Inno Setup translation; the installer speaks English to it.
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[CustomMessages]
english.AddToPath=Add Hex to the PATH (run "hex data.bin" from a terminal)
spanish.AddToPath=Añadir Hex al PATH (ejecutar "hex datos.bin" desde una terminal)
italian.AddToPath=Aggiungi Hex al PATH (esegui "hex dati.bin" da un terminale)
english.Integration=Integration:
spanish.Integration=Integración:
italian.Integration=Integrazione:
english.OpenWithHex=Open with Hex
spanish.OpenWithHex=Abrir con Hex
italian.OpenWithHex=Apri con Hex
english.AddToMenu=Add "Open with Hex" to the menu of every file
spanish.AddToMenu=Añadir "Abrir con Hex" al menú de todos los archivos
italian.AddToMenu=Aggiungi "Apri con Hex" al menu di tutti i file

[Tasks]
Name: "addtopath"; Description: "{cm:AddToPath}"; GroupDescription: "{cm:Integration}"
Name: "filemenu"; Description: "{cm:AddToMenu}"; GroupDescription: "{cm:Integration}"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion

; The app sets the explicit AppUserModelID codes.tanis.hex, so the shortcuts must carry the
; same one or taskbar pinning and grouping break.
[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#AppId}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#AppId}"; Tasks: desktopicon

; HKA is HKCU here (lowest privileges), so nothing needs admin.
[Registry]
; The user PATH, only when Hex is not on it yet; [Code] removes it on uninstall.
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddPath(ExpandConstant('{app}'))
; Hex in the "Open with" list of any file. It never takes the extensions of others.
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""
; "Open with Hex" in the menu of every file, when it is asked for.
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppId}"; ValueType: string; ValueName: ""; ValueData: "{cm:OpenWithHex}"; Flags: uninsdeletekey; Tasks: filemenu
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppId}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Tasks: filemenu
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppId}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: filemenu

; Interactively, a checkbox on the last page. Silent installs do not launch Hex, except when
; the in-app updater asks for it with /relaunch=1.
[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: RelaunchRequested

[Code]
function RelaunchRequested: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:relaunch|0}') = '1');
end;

const
  EnvironmentKey = 'Environment';

{ Whether Dir is missing from the user PATH, compared without case and trailing backslash. }
function NeedsAddPath(Dir: string): Boolean;
var
  Path: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(RemoveBackslashUnlessRoot(Dir)) + ';',
    ';' + Uppercase(Path) + ';') = 0;
end;

{ Removes the install folder from the user PATH when Hex is uninstalled. }
procedure RemovePath(Dir: string);
var
  Path, Upper, Entry: string;
  Index: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path) then
    exit;
  { Upper is Path with a ';' in front, so a match at Index there starts at Index - 1 in Path:
    the ';' before the folder, or nothing when the folder is the first entry. }
  Entry := ';' + Uppercase(RemoveBackslashUnlessRoot(Dir));
  Upper := ';' + Uppercase(Path);
  Index := Pos(Entry + ';', Upper + ';');
  if Index = 0 then
    exit;
  if Index > 1 then
    Delete(Path, Index - 1, Length(Entry))
  else
  begin
    { The first entry: the folder without a ';' before it, then the ';' after it, if any. }
    Delete(Path, 1, Length(Entry) - 1);
    if (Length(Path) > 0) and (Path[1] = ';') then
      Delete(Path, 1, 1);
  end;
  RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemovePath(ExpandConstant('{app}'));
end;
