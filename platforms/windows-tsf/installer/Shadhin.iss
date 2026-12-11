; Advanced Zero-Setup Inno Setup Installer for Shadhin (Windows x64)
; Features:
; - Clean upgrade replacement from legacy Bangla IME installs (terminates old processes & cleans legacy Run entries)
; - Embeds unified vector-rendered shadhin.ico across setup wizard, Start Menu, Desktop & Add/Remove Programs
; - Applies UWP/AppContainer (S-1-15-2-1 RX + Low Mandatory Level S-1-16-4096) ACLs
; - Registers bangla_windows_tsf.dll COM server & activates bn-BD TSF profile without Control Panel steps
; - Launches a single tray instance under the interactive user token

#ifndef AppVersion
  #define AppVersion GetEnv("SHADHIN_VERSION")
#endif

[Setup]
AppId={{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}
AppName=Shadhin
AppVerName=Shadhin {#AppVersion}
AppVersion={#AppVersion}
AppPublisher=Shadhin Contributors
DefaultDirName={autopf}\Shadhin
DefaultGroupName=Shadhin
SetupIconFile=..\res\shadhin.ico
UninstallDisplayIcon={app}\shadhin.exe
UninstallDisplayName=Shadhin — Bengali IME & Voice
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
PrivilegesRequired=admin
ChangesEnvironment=yes
CloseApplications=force
CloseApplicationsFilter=shadhin.exe,bangla-gui.exe,bangla_voice_cli.exe
RestartApplications=no
OutputDir=..\..\..\target\dist
OutputBaseFilename=Shadhin-Setup-Windows-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
WizardResizable=yes
DisableProgramGroupPage=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start Shadhin tray indicator automatically at Windows login (recommended)"; Flags: checkedonce
Name: "activateim"; Description: "Enable and select Shadhin (bn-BD) keyboard service immediately for F12 typing"; Flags: checkedonce
Name: "desktopicon"; Description: "Create a Desktop shortcut for Shadhin"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{app}\bangla-gui.exe"
Type: files; Name: "{autoprograms}\Bangla IME.lnk"

[Files]
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\shadhin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\target\x86_64-pc-windows-msvc\release\bangla_voice_cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\target\bn_seed.fst"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\res\shadhin.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\..\data\icons\shadhin.svg"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\scripts\install-tsf.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Shadhin"; Filename: "{app}\shadhin.exe"; IconFilename: "{app}\shadhin.ico"
Name: "{autoprograms}\Shadhin (Tray)"; Filename: "{app}\shadhin.exe"; Parameters: "--tray"; IconFilename: "{app}\shadhin.ico"
Name: "{autodesktop}\Shadhin"; Filename: "{app}\shadhin.exe"; IconFilename: "{app}\shadhin.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "BanglaIME"; Flags: deletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Shadhin"; ValueData: """{app}\shadhin.exe"" --tray"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "icacls.exe"; Parameters: """{app}"" /grant ""*S-1-15-2-1:(OI)(CI)(RX)"" /T"; Flags: runhidden waituntilterminated; StatusMsg: "Applying UWP/AppContainer read permissions..."
Filename: "icacls.exe"; Parameters: """{app}\bangla_windows_tsf.dll"" /setintegritylevel Low"; Flags: runhidden waituntilterminated; StatusMsg: "Setting Low Mandatory Level integrity on TSF DLL..."
Filename: "regsvr32.exe"; Parameters: "/s ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated; StatusMsg: "Registering Shadhin TSF COM service..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipRunKey"; Tasks: activateim; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Enabling Shadhin keyboard layout for current user..."
Filename: "{app}\shadhin.exe"; Parameters: "--tray"; Description: "Launch Shadhin tray now (Press F12 anywhere to type বাংলা)"; Flags: nowait postinstall runasoriginaluser skipifsilent
Filename: "{app}\shadhin.exe"; Parameters: "--tray"; Flags: nowait runasoriginaluser skipifnotsilent

[UninstallRun]
Filename: "taskkill.exe"; Parameters: "/F /IM shadhin.exe"; Flags: runhidden waituntilterminated; RunOnceId: "KillShadhinTray"
Filename: "regsvr32.exe"; Parameters: "/s /u ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated; RunOnceId: "UnregisterShadhinTSF"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if CurStep = ssInstall then
  begin
    Exec('taskkill.exe', '/F /IM bangla-gui.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Exec('taskkill.exe', '/F /IM shadhin.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;
