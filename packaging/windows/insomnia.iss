; Per-user Windows installer for Insomnia.
; Installs only under %LOCALAPPDATA%\Programs\Insomnia (no admin/UAC required)
; and never modifies artwork or settings in %LOCALAPPDATA%\InsomniaPainter.

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

#ifndef BinaryPath
  #define BinaryPath "..\..\target\release\insomnia.exe"
#endif

#ifndef OutputDir
  #define OutputDir "..\..\target\dist"
#endif

[Setup]
AppId={{8C6B427E-4D7A-4F8B-B69C-9E3E5B0B1D4A}}
AppName=Insomnia
AppVersion={#AppVersion}
AppVerName=Insomnia {#AppVersion}
AppPublisher=SanzharKuandyk
AppPublisherURL=https://github.com/SanzharKuandyk/insomnia
AppSupportURL=https://github.com/SanzharKuandyk/insomnia/issues
AppUpdatesURL=https://github.com/SanzharKuandyk/insomnia/releases
DefaultDirName={autopf}\Insomnia
DefaultGroupName=Insomnia
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir={#OutputDir}
OutputBaseFilename=Insomnia-{#AppVersion}-windows-x64-setup
LicenseFile=..\..\LICENSE
UninstallDisplayIcon={app}\insomnia.exe
UninstallDisplayName=Insomnia
CloseApplications=yes
CloseApplicationsFilter=insomnia.exe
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
Name: "{autoprograms}\Insomnia"; Filename: "{app}\insomnia.exe"
Name: "{autodesktop}\Insomnia"; Filename: "{app}\insomnia.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\insomnia.exe"; Description: "{cm:LaunchProgram,Insomnia}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\insomnia.exe"; Flags: nowait skipifnotsilent; Check: ShouldLaunchAfterSilentUpdate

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
