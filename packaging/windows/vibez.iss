; Inno Setup script for the vibez installer.
; Built in CI with: ISCC /DMyAppVersion=<version> vibez.iss

#ifndef MyAppVersion
#define MyAppVersion "0.0.0"
#endif

[Setup]
AppId={{8F2C1B6A-4E1D-4C6B-9A57-3D2E9C4B7F10}
AppName=FONIQ
AppVersion={#MyAppVersion}
AppPublisher=Alex Wanyoike
AppPublisherURL=https://github.com/ant25fr/Vybe
DefaultDirName={autopf}\vibez
DefaultGroupName=FONIQ
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
OutputBaseFilename=vibez-setup
; Emit next to the repo root so CI picks it up without /O quoting games
OutputDir=..\..
SetupIconFile=..\..\assets\icon\vibez.ico
UninstallDisplayIcon={app}\vibez.exe
Compression=lzma2
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop icon"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "..\..\target\release\vibez.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\vibez-plugin-scan.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\vibez-plugin-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo.vibez"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-dnb.vibez"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; Shortcuts left by versions installed under the former name.
Type: files; Name: "{group}\vibez.lnk"
Type: files; Name: "{autodesktop}\vibez.lnk"

[Icons]
Name: "{group}\FONIQ"; Filename: "{app}\vibez.exe"
Name: "{autodesktop}\FONIQ"; Filename: "{app}\vibez.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\vibez.exe"; Description: "Launch FONIQ"; Flags: nowait postinstall skipifsilent
