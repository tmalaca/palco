; Palco for Windows: the installer (Inno Setup 6). Built by .github/workflows/build.yml:
;   iscc /DVersion=0.5.5 /DSource=<folder with palco.exe and its DLLs> packaging\windows\palco.iss
; Installs for the current user (no administrator password), with a Start menu entry,
; an optional desktop icon and an uninstaller. The songs stay in %APPDATA%\Palco.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\target\release"
#endif

[Setup]
AppId={{6E2A4C1B-9F3D-4B7A-8E15-2C0D7B9A4F61}
AppName=Palco
AppVersion={#Version}
AppPublisher=Palco
AppPublisherURL=https://github.com/cp1975-byte/palco
DefaultDirName={autopf}\Palco
DefaultGroupName=Palco
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Palco-{#Version}-windows-x64-setup
SetupIconFile=palco.ico
UninstallDisplayIcon={app}\palco.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\..\LICENSE

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Source}\palco.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Source}\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\THIRD-PARTY.txt"; DestDir: "{app}"

[Icons]
Name: "{group}\Palco"; Filename: "{app}\palco.exe"
Name: "{group}\{cm:UninstallProgram,Palco}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Palco"; Filename: "{app}\palco.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\palco.exe"; Description: "{cm:LaunchProgram,Palco}"; Flags: nowait postinstall skipifsilent
