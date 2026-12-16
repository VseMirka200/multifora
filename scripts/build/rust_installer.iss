; Отдельный идентификатор установщика позволяет Preview работать рядом со стабильным выпуском.
#ifndef MyAppVersion
  #error Specify MyAppVersion.
#endif

[Setup]
AppId={{ACF0158C-1DD8-47EA-AC3C-18B36F2B5342}
AppName=Мультифора (Rust migration preview)
AppVersion={#MyAppVersion}
AppPublisher=VseMirka200
AppPublisherURL=https://github.com/VseMirka200/multifora
LicenseFile=..\..\licenses\Multifora-and-ArtCraft.txt
DefaultDirName={autopf}\Multifora-Rust-Preview
DefaultGroupName=Мультифора (Rust preview)
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UsePreviousAppDir=yes
CloseApplications=yes
RestartApplications=no
OutputDir=..\..\dist\rust-migration\installer
OutputBaseFilename=Multifora-Rust-Preview-Setup-{#MyAppVersion}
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
Source: "..\..\dist\rust-migration\Multifora\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Мультифора (Rust preview)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Мультифора (Rust preview)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"; Tasks: desktopicon
