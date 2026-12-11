#ifndef MyAppVersion
  #error Specify MyAppVersion or run build_installer.bat.
#endif

[Setup]
AppId={{52A0322B-B489-42FC-A4E9-25B69CE180EC}
AppName=Мультифора
AppVersion={#MyAppVersion}
AppPublisher=VseMirka200
AppPublisherURL=https://github.com/VseMirka200/multifora
LicenseFile=..\..\licenses\Multifora-and-ArtCraft.txt
DefaultDirName={autopf}\Multifora
DefaultGroupName=Мультифора
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
UsePreviousAppDir=yes
CloseApplications=yes
RestartApplications=no
OutputDir=..\..\dist\installer
OutputBaseFilename=Multifora-Setup-{#MyAppVersion}
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\Multifora.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\dist\Multifora-Rust\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef RustEngineBundle
Source: "{#RustEngineBundle}\*"; DestDir: "{app}\engines\bundled"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif

[InstallDelete]
Type: filesandordirs; Name: "{app}\_internal"

[Icons]
Name: "{group}\Мультифора"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Мультифора"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Multifora.exe"; Description: "{cm:LaunchProgram,Мультифора}"; Flags: nowait postinstall skipifsilent
