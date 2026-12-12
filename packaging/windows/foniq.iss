; Inno Setup script for the FONIQ installer.
; Built in CI with: ISCC /DMyAppVersion=<version> foniq.iss

#ifndef MyAppVersion
#define MyAppVersion "0.0.0"
#endif

[Setup]
AppId={{8F2C1B6A-4E1D-4C6B-9A57-3D2E9C4B7F10}
AppName=FONIQ
AppVersion={#MyAppVersion}
AppPublisher=Alex Wanyoike
AppPublisherURL=https://github.com/ant25fr/Foniq
DefaultDirName={autopf}\FONIQ
DefaultGroupName=FONIQ
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
OutputBaseFilename=foniq-setup
; Emit next to the repo root so CI picks it up without /O quoting games
OutputDir=..\..
SetupIconFile=..\..\assets\icon\foniq.ico
UninstallDisplayIcon={app}\foniq.exe
Compression=lzma2
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop icon"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "..\..\target\release\foniq.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\foniq-plugin-scan.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\foniq-plugin-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\foniq-stem-worker.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\onnxruntime\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\onnxruntime\ONNXRUNTIME-*.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-dnb.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-liquid.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-jumpup.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-perform.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-anthem.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-meridian.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-lofi.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-psytrance.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-minimal.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-trap-bazaar.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo-trap-minaret.foniq"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\FONIQ"; Filename: "{app}\foniq.exe"
Name: "{autodesktop}\FONIQ"; Filename: "{app}\foniq.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\foniq.exe"; Description: "Launch FONIQ"; Flags: nowait postinstall skipifsilent
