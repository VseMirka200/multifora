; Идентификаторы каналов позволяют устанавливать стабильный выпуск и Preview рядом.
#ifndef MyAppVersion
  #error Specify MyAppVersion.
#endif

[Setup]
#ifdef Production
AppId={{03513593-C466-485D-A8C7-B8EC9EE1F3E2}
AppName=Мультифора
DefaultDirName={autopf}\Multifora-Rust
DefaultGroupName=Мультифора (Rust)
OutputDir=..\..\dist\rust-release\installer
#ifdef SignedPackage
OutputBaseFilename=Multifora-Rust-Setup-{#MyAppVersion}
VersionInfoVersion={#MyAppVersion}.1
#else
OutputBaseFilename=Multifora-Rust-Manual-Setup-{#MyAppVersion}
#endif
#else
AppId={{ACF0158C-1DD8-47EA-AC3C-18B36F2B5342}
AppName=Мультифора (Rust migration preview)
DefaultDirName={autopf}\Multifora-Rust-Preview
DefaultGroupName=Мультифора (Rust preview)
OutputDir=..\..\dist\rust-migration\installer
#ifdef SignedPackage
OutputBaseFilename=Multifora-Rust-Preview-Signed-Setup-{#MyAppVersion}
VersionInfoVersion={#MyAppVersion}.2
#else
OutputBaseFilename=Multifora-Rust-Preview-Setup-{#MyAppVersion}
#endif
#endif
#ifdef SignedPackage
SignTool=multifora
SignedUninstaller=yes
#endif
AppVersion={#MyAppVersion}
AppPublisher=VseMirka200
AppPublisherURL=https://github.com/VseMirka200/multifora
LicenseFile=..\..\licenses\Multifora-and-ArtCraft.txt
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UsePreviousAppDir=yes
CloseApplications=yes
RestartApplications=no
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
#ifdef Production
Source: "..\..\dist\rust-release\Multifora\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#else
Source: "..\..\dist\rust-migration\Multifora\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif

[Icons]
#ifdef Production
Name: "{group}\Мультифора (Rust)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Мультифора (Rust)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"; Tasks: desktopicon
#else
Name: "{group}\Мультифора (Rust preview)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Мультифора (Rust preview)"; Filename: "{app}\Multifora.exe"; WorkingDir: "{app}"; Tasks: desktopicon
#endif
