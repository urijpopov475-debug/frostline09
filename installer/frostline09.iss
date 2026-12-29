; FROSTLINE 09: LAST EXPRESS — установщик Windows (Inno Setup 6).
; Компиляция: ISCC.exe installer\frostline09.iss  (или scripts\build_installer.ps1)
; Результат:  dist\Frostline09_Setup.exe

#define AppName "FROSTLINE 09: LAST EXPRESS"
#define AppShortName "FROSTLINE 09"
#define AppVersion "1.0.0"
#define AppPublisher "FROSTLINE 09"
#define AppExeName "frostline09.exe"

[Setup]
; Уникальный идентификатор приложения (не менять между версиями).
AppId={{7E0F5A5C-9D0B-4B7E-9F2A-0F0909F7057E}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\FROSTLINE 09
DefaultGroupName={#AppShortName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Frostline09_Setup
SetupIconFile=frostline09.ico
UninstallDisplayIcon={app}\frostline09.ico
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
VersionInfoVersion=1.0.0.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription=FROSTLINE 09: LAST EXPRESS - установщик
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "..\target\release\frostline09.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "frostline09.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README_FROSTLINE09.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppShortName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\frostline09.ico"; Comment: "{#AppName}"
Name: "{group}\{cm:UninstallProgram,{#AppShortName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppShortName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\frostline09.ico"; Comment: "{#AppName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
