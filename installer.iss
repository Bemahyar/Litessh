#ifndef MyAppVersion
  #define MyAppVersion "0.7.3"
#endif

[Setup]
AppId={{8D7E4A91-2C63-4B18-9A55-7F0E6B12C840}
AppName=LiteSSH
AppVersion={#MyAppVersion}
AppPublisher=Bemahyar
DefaultDirName={localappdata}\Programs\LiteSSH
DefaultGroupName=LiteSSH
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=LiteSSH-Setup
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\litessh.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"; Flags: checkedonce

[Files]
Source: "target\release\litessh.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\LiteSSH"; Filename: "{app}\litessh.exe"
Name: "{autodesktop}\LiteSSH"; Filename: "{app}\litessh.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\litessh.exe"; Description: "Launch LiteSSH"; Flags: nowait postinstall skipifsilent
