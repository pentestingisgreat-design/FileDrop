; Inno Setup script for FileDrop.
;
; Build (from the repository root, on a Windows machine with Inno Setup 6):
;   ISCC /DMyAppVersion=1.0.0 /DMySource=%CD%\target\release /DMyOutputDir=%CD%\out packaging\windows\filedrop.iss
;
; The installer needs no administrator rights: it installs per user into
; %LOCALAPPDATA%\Programs\FileDrop and only touches HKCU.

#define MyAppName "FileDrop"
#define MyAppPublisher "FileDrop contributors"
#define MyAppURL "https://github.com/pentestingisgreat-design/FileDrop"
#define MyAppExeName "filedrop.exe"

#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif
#ifndef MySource
  #define MySource "..\..\target\release"
#endif
#ifndef MyOutputDir
  #define MyOutputDir "..\..\out"
#endif

[Setup]
AppId={{5D0C6E52-6A2E-4E25-9E4B-8C1B0E7A31C4}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\FileDrop
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
OutputDir={#MyOutputDir}
OutputBaseFilename=FileDrop-{#MyAppVersion}-windows-x86_64-setup
SetupIconFile=filedrop.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
InfoBeforeFile=README.txt

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "firewall"; Description: "Allow FileDrop through Windows Firewall on private networks (asks for administrator once)"; GroupDescription: "Ready to receive:"; Flags: checkedonce
Name: "addtopath"; Description: "Add FileDrop to this user's PATH (open it from any terminal)"; GroupDescription: "Command line:"; Flags: checkedonce
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "{#MySource}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{cmd}"; Parameters: "/k ""{app}\{#MyAppExeName}"""; WorkingDir: "{userdocs}"; Comment: "Open FileDrop in a terminal"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{cmd}"; Parameters: "/k ""{app}\{#MyAppExeName}"""; WorkingDir: "{userdocs}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: NeedsAddPath('{app}'); Tasks: addtopath
; The console window should stay open when FileDrop exits from a shortcut.
Root: HKCU; Subkey: "Console\{#MyAppExeName}"; ValueType: dword; ValueName: "ScreenBufferSize"; ValueData: $00120064; Flags: uninsdeletekey

[Run]
Filename: "{cmd}"; Parameters: "/k ""{app}\{#MyAppExeName}"""; WorkingDir: "{userdocs}"; Description: "Open FileDrop now"; Flags: postinstall nowait skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
function NeedsAddPath(Param: string): Boolean;
var
  PathValue: string;
  Normalized: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', PathValue) then
  begin
    Result := True;
    exit;
  end;
  Normalized := ';' + Lowercase(PathValue) + ';';
  Result := Pos(';' + Lowercase(Param) + ';', Normalized) = 0;
end;

procedure RemoveFromPath(Param: string);
var
  PathValue: string;
  Updated: string;
  Target: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', PathValue) then
    exit;
  Target := ';' + Lowercase(Param) + ';';
  Updated := ';' + Lowercase(PathValue) + ';';
  StringChangeEx(Updated, Target, ';', True);
  while Pos(';;', Updated) > 0 do
    StringChangeEx(Updated, ';;', ';', True);
  if (Length(Updated) > 1) and (Updated[1] = ';') then
    Delete(Updated, 1, 1);
  if (Length(Updated) > 0) and (Updated[Length(Updated)] = ';') then
    Delete(Updated, Length(Updated), 1);
  RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Updated);
end;

procedure RunElevated(FileName, Params: String);
var
  ResultCode: Integer;
begin
  { netsh needs administrator rights, so this raises one UAC prompt. A refusal is
    not fatal: FileDrop still installs, it just asks for the firewall rule on
    first run instead. }
  if not ShellExec('runas', FileName, Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    Log('firewall rule request was not elevated')
  else
    Log('netsh exited with code ' + IntToStr(ResultCode));
end;

procedure AddFirewallRule;
begin
  RunElevated(ExpandConstant('{sys}\netsh.exe'),
    'advfirewall firewall add rule name="FileDrop" dir=in action=allow program="' +
    ExpandConstant('{app}\{#MyAppExeName}') + '" enable=yes profile=private');
end;

procedure RemoveFirewallRule;
begin
  RunElevated(ExpandConstant('{sys}\netsh.exe'),
    'advfirewall firewall delete rule name="FileDrop"');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('firewall') then
    AddFirewallRule;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    RemoveFirewallRule;
    RemoveFromPath(ExpandConstant('{app}'));
  end;
end;
