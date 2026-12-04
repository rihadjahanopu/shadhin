; Zero-Setup Inno Setup Installer for Bangla IME (Windows x64)
; Installs the TSF COM IME DLL, GUI Tray/Settings, Voice Host & seed FST dictionary,
; applies AppContainer ACLs, activates bn-BD TSF without Settings clicks, and enables F12 mode toggle.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}
AppName=Bangla IME
AppVersion={#AppVersion}
AppPublisher=Bangla IME Contributors
DefaultDirName={autopf}\BanglaIME
DefaultGroupName=Bangla IME
UninstallDisplayIcon={app}\bangla-gui.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
OutputDir=..\..\..\target\dist
OutputBaseFilename=BanglaIME-Setup-Windows-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start Bangla IME tray indicator automatically at Windows login (recommended)"; Flags: checkedonce

[Files]
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\bangla-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\bangla_voice_cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\target\bn_seed.fst"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\scripts\install-tsf.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Bangla IME"; Filename: "{app}\bangla-gui.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "BanglaIME"; ValueData: """{app}\bangla-gui.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "icacls.exe"; Parameters: """{app}"" /grant ""*S-1-15-2-1:(OI)(CI)(RX)"" /T"; Flags: runhidden waituntilterminated
Filename: "icacls.exe"; Parameters: """{app}\bangla_windows_tsf.dll"" /setintegritylevel Low"; Flags: runhidden waituntilterminated
Filename: "regsvr32.exe"; Parameters: "/s ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch"; Flags: runasoriginaluser runhidden waituntilterminated
Filename: "{app}\bangla-gui.exe"; Description: "Launch Bangla IME tray now (Press F12 anywhere to type বাংলা)"; Flags: nowait postinstall runasoriginaluser skipifsilent

[UninstallRun]
Filename: "regsvr32.exe"; Parameters: "/s /u ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated
