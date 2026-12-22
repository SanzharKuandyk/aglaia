; Per-user Windows installer for Aglaia.
; Installs only under %LOCALAPPDATA%\Programs\Aglaia (no admin/UAC required)
; and never modifies artwork or settings in %LOCALAPPDATA%\InsomniaPainter.

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

#ifndef BinaryPath
  #define BinaryPath "..\..\target\release\aglaia.exe"
#endif

#ifndef OutputDir
  #define OutputDir "..\..\target\dist"
#endif

[Setup]
AppId={{8C6B427E-4D7A-4F8B-B69C-9E3E5B0B1D4A}}
AppName=Aglaia
AppVersion={#AppVersion}
AppVerName=Aglaia {#AppVersion}
AppPublisher=SanzharKuandyk
AppPublisherURL=https://github.com/SanzharKuandyk/aglaia
AppSupportURL=https://github.com/SanzharKuandyk/aglaia/issues
AppUpdatesURL=https://github.com/SanzharKuandyk/aglaia/releases
DefaultDirName={autopf}\Aglaia
DefaultGroupName=Aglaia
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir={#OutputDir}
OutputBaseFilename=Aglaia-{#AppVersion}-windows-x64-setup
LicenseFile=..\..\LICENSE
UninstallDisplayIcon={app}\aglaia.exe
UninstallDisplayName=Aglaia
CloseApplications=yes
CloseApplicationsFilter=aglaia.exe
RestartApplications=no
ChangesAssociations=no
DisableWelcomePage=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\config\editor.example.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Aglaia"; Filename: "{app}\aglaia.exe"
Name: "{autodesktop}\Aglaia"; Filename: "{app}\aglaia.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\aglaia.exe"; Description: "{cm:LaunchProgram,Aglaia}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\aglaia.exe"; Flags: nowait skipifnotsilent; Check: ShouldLaunchAfterSilentUpdate

[Code]
function ShouldLaunchAfterSilentUpdate: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), '/LAUNCHAFTERUPDATE') = 0 then
    begin
      Result := True;
      Exit;
    end;
  end;
end;
