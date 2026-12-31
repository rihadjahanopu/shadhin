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
OutputBaseFilename=shadhin-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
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
Source: "..\..\..\data\fonts\NotoSansBengali-Regular.ttf"; DestDir: "{autofonts}"; FontInstall: "Noto Sans Bengali"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\..\..\data\fonts\NotoSansBengali-Bold.ttf"; DestDir: "{autofonts}"; FontInstall: "Noto Sans Bengali Bold"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\..\..\data\fonts\OFL-NotoSansBengali.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\..\data\fonts\Kalpurush.ttf"; DestDir: "{autofonts}"; FontInstall: "Kalpurush"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\..\..\data\fonts\OFL-Kalpurush.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\..\data\fonts\NotoSansSylotiNagri-Regular.ttf"; DestDir: "{autofonts}"; FontInstall: "Noto Sans Syloti Nagri"; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\..\..\data\fonts\OFL-NotoSansSylotiNagri.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Shadhin"; Filename: "{app}\shadhin.exe"; IconFilename: "{app}\shadhin.ico"
Name: "{autoprograms}\Shadhin (Tray)"; Filename: "{app}\shadhin.exe"; Parameters: "--tray"; IconFilename: "{app}\shadhin.ico"
Name: "{autodesktop}\Shadhin"; Filename: "{app}\shadhin.exe"; IconFilename: "{app}\shadhin.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "BanglaIME"; Flags: deletevalue

[Run]
Filename: "icacls.exe"; Parameters: """{app}"" /grant ""*S-1-15-2-1:(OI)(CI)(RX)"" /T"; Flags: runhidden waituntilterminated; StatusMsg: "Applying UWP/AppContainer read permissions..."
Filename: "icacls.exe"; Parameters: """{app}\bangla_windows_tsf.dll"" /setintegritylevel Low"; Flags: runhidden waituntilterminated; StatusMsg: "Setting Low Mandatory Level integrity on TSF DLL..."
Filename: "regsvr32.exe"; Parameters: "/s ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated; StatusMsg: "Registering Shadhin TSF COM service..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipRunKey -SkipUserActivation"; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Applying AppContainer permissions for Shadhin settings..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipUserActivation -SkipConfigAcl -AutostartMode RespectConfig"; Check: WizardSilent; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Preserving Shadhin tray startup setting..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipUserActivation -SkipConfigAcl -AutostartMode Enable"; Check: InteractiveAutostartEnabled; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Registering instant zero-delay Shadhin tray startup..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipUserActivation -SkipConfigAcl -AutostartMode Disable"; Check: InteractiveAutostartDisabled; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Updating Shadhin tray startup preference..."
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-tsf.ps1"" -UserActivationOnly -SkipGuiLaunch -SkipRunKey -SkipConfigAcl"; Tasks: activateim; Flags: runasoriginaluser runhidden waituntilterminated; StatusMsg: "Enabling and switching to Shadhin keyboard layout..."
Filename: "{app}\shadhin.exe"; Parameters: "--tray"; Description: "Launch Shadhin tray now (Press F12 anywhere to type বাংলা)"; Flags: nowait postinstall runasoriginaluser skipifsilent
Filename: "{app}\shadhin.exe"; Parameters: "--tray"; Flags: nowait runasoriginaluser skipifnotsilent

[UninstallRun]
Filename: "taskkill.exe"; Parameters: "/F /IM shadhin.exe"; Flags: runhidden waituntilterminated; RunOnceId: "KillShadhinTray"
Filename: "schtasks.exe"; Parameters: "/Delete /TN ""Shadhin Tray"" /F"; Flags: runhidden waituntilterminated; RunOnceId: "DeleteShadhinTrayTask"
Filename: "reg.exe"; Parameters: "delete ""HKCU\Software\Microsoft\Windows\CurrentVersion\Run"" /v ""Shadhin"" /f"; Flags: runhidden waituntilterminated; RunOnceId: "DeleteShadhinRunKey"
Filename: "regsvr32.exe"; Parameters: "/s /u ""{app}\bangla_windows_tsf.dll"""; Flags: runhidden waituntilterminated; RunOnceId: "UnregisterShadhinTSF"

[UninstallDelete]
Type: files; Name: "{app}\bangla_windows_tsf.dll.old-*"

[Code]
function GetTickCount: DWORD; external 'GetTickCount@kernel32.dll stdcall';

procedure CleanupOldTsfDlls(AppDir: String);
var
  FindRec: TFindRec;
begin
  if FindFirst(AddBackslash(AppDir) + 'bangla_windows_tsf.dll.old-*', FindRec) then
  begin
    try
      repeat
        DeleteFile(AddBackslash(AppDir) + FindRec.Name);
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
end;

procedure MoveLockedTsfDllAside(AppDir: String);
var
  DllPath: String;
  BackupPath: String;
begin
  DllPath := AddBackslash(AppDir) + 'bangla_windows_tsf.dll';
  if not FileExists(DllPath) then
    Exit;
  if DeleteFile(DllPath) then
    Exit;
  { NTFS lets us rename a mapped in-use DLL so the new DLL installs immediately without reboot. }
  BackupPath := DllPath + '.old-' + IntToStr(GetTickCount);
  RenameFile(DllPath, BackupPath);
end;

function InteractiveAutostartEnabled: Boolean;
begin
  Result := (not WizardSilent) and WizardIsTaskSelected('autostart');
end;

function InteractiveAutostartDisabled: Boolean;
begin
  Result := (not WizardSilent) and (not WizardIsTaskSelected('autostart'));
end;

function SettingsHasRunAtStartupTrue: Boolean;
var
  CfgPath: String;
  Lines: TArrayOfString;
  I: Integer;
  S: String;
begin
  Result := False;
  CfgPath := ExpandConstant('{localappdata}\Shadhin\settings.ini');
  if not FileExists(CfgPath) then
    Exit;
  if not LoadStringsFromFile(CfgPath, Lines) then
    Exit;
  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    S := Lowercase(Trim(Lines[I]));
    if Pos('run_at_startup=', S) = 1 then
    begin
      S := Trim(Copy(S, Length('run_at_startup=') + 1, Length(S)));
      Result := (S = 'true') or (S = '1') or (S = 'yes') or (S = 'on');
      Exit;
    end;
  end;
end;

var
  AutostartTaskSynced: Boolean;

procedure CurPageChanged(CurPageID: Integer);
var
  I: Integer;
begin
  { Heal stale Inno Setup "Deselected Tasks" memory once per wizard run when settings.ini says run_at_startup=true. }
  if (CurPageID = wpSelectTasks) and (not AutostartTaskSynced) then
  begin
    AutostartTaskSynced := True;
    if SettingsHasRunAtStartupTrue then
    begin
      for I := 0 to WizardForm.TasksList.Items.Count - 1 do
      begin
        if Pos('Start Shadhin tray indicator automatically', WizardForm.TasksList.Items[I]) > 0 then
          WizardForm.TasksList.Checked[I] := True;
      end;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
  AppDir: String;
begin
  if CurStep = ssInstall then
  begin
    Exec('taskkill.exe', '/F /IM bangla-gui.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Exec('taskkill.exe', '/F /IM shadhin.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    AppDir := ExpandConstant('{app}');
    CleanupOldTsfDlls(AppDir);
    MoveLockedTsfDllAside(AppDir);
  end;
end;
