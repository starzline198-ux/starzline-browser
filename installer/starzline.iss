; Builds the one file people need: Starzline-Setup-<version>.exe. Run through tools/release.ps1.
; Installs for the current person only, so Windows never asks for an administrator.
#ifndef Version
  #define Version "1.0.0"
#endif
#define Bin "..\src\rust\target\release"
[Setup]
AppId={{7C1B7B1E-52B0-4F0E-9A53-5E1D3E0B6A21}
AppName=Starzline Browser
AppVersion={#Version}
AppPublisher=Starzline
VersionInfoVersion={#Version}
VersionInfoDescription=Starzline Browser Setup
DefaultDirName={autopf}\Starzline
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\dist
OutputBaseFilename=Starzline-Setup-{#Version}
SetupIconFile=..\src\Starzline\Assets\starzline.ico
UninstallDisplayIcon={app}\Starzline.exe
UninstallDisplayName=Starzline Browser
WizardStyle=modern
WizardSmallImageFile=wizard-small.png
Compression=lzma2/max
SolidCompression=yes
ChangesAssociations=yes

[Tasks]
Name: desktop; Description: "Put a shortcut on the desktop"

[Files]
Source: "{#Bin}\Starzline.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\shield\*"; DestDir: "{app}\shield"; Flags: ignoreversion recursesubdirs
Source: "..\THIRD-PARTY.md"; DestDir: "{app}"; DestName: "Licences.txt"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "License.txt"; Flags: ignoreversion

; files the first version (C#) needed and this one doesn't
[InstallDelete]
Type: files; Name: "{app}\Starzline.exe.config"
Type: files; Name: "{app}\Microsoft.Web.WebView2.Core.dll"
Type: files; Name: "{app}\Newtonsoft.Json.dll"

[Icons]
Name: "{autoprograms}\Starzline"; Filename: "{app}\Starzline.exe"; AppUserModelID: "Starzline.Browser"
Name: "{autodesktop}\Starzline"; Filename: "{app}\Starzline.exe"; Tasks: desktop; AppUserModelID: "Starzline.Browser"

[Registry]
; tells Windows that Starzline can be chosen as the default browser; it doesn't make it the default
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML"; ValueType: string; ValueData: "Starzline document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML\DefaultIcon"; ValueType: string; ValueData: "{app}\Starzline.exe,0"
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML\shell\open\command"; ValueType: string; ValueData: """{app}\Starzline.exe"" --url ""%1"""
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline"; ValueType: string; ValueData: "Starzline"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\DefaultIcon"; ValueType: string; ValueData: "{app}\Starzline.exe,0"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\shell\open\command"; ValueType: string; ValueData: """{app}\Starzline.exe"""
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Starzline"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A browser that keeps memory use down"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "StarzlineHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "StarzlineHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "StarzlineHTML"
Root: HKCU; Subkey: "Software\Clients\StartMenuInternet\Starzline\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "StarzlineHTML"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Starzline"; ValueData: "Software\Clients\StartMenuInternet\Starzline\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\Starzline.exe"; Description: "Open Starzline"; Flags: nowait postinstall skipifsilent

[Code]
const WebView2 = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
      Running = 'StarzlineBrowserRunning';
var Fetch: TDownloadWizardPage;
    Installed: Boolean;

{ Starzline has to be closed first. When it's updating itself it closes just as this starts, so there's a wait and no question. }
function Closed(Quiet: Boolean; Ask: String): Boolean;
var Tries: Integer;
begin
  for Tries := 1 to 120 do begin
    if not CheckForMutexes(Running) then begin
      if Tries > 1 then Sleep(300);
      Result := True;
      exit;
    end;
    if not Quiet then begin
      if MsgBox(Ask, mbError, MB_OKCANCEL) <> IDOK then break;
    end else Sleep(250);
  end;
  Result := False;
end;

function InitializeSetup: Boolean;
begin
  Result := Closed(WizardSilent, 'Starzline is open. Close all its windows, then choose OK to carry on.');
end;

function InitializeUninstall: Boolean;
begin
  Result := Closed(UninstallSilent, 'Starzline is open. Close all its windows, then choose OK to remove it.');
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then Installed := True;
end;

{ An update opens Starzline again, whether or not it worked. }
procedure DeinitializeSetup;
var Back, Args: String; Code: Integer;
begin
  Back := ExpandConstant('{param:back}');
  if (Back = '') or not WizardSilent then exit;
  if Installed then Args := '--updated' else Args := '--update-failed';
  if ExpandConstant('{param:profile}') <> '' then Args := Args + ' "--data-dir=' + ExpandConstant('{param:profile}') + '"';
  if not Exec(Back, Args, ExtractFileDir(Back), SW_SHOWNORMAL, ewNoWait, Code) then Log('Starzline could not be opened again');
end;

function HasWebView2: Boolean;
var V: String;
begin
  Result := (RegQueryStringValue(HKLM32, WebView2, 'pv', V) or RegQueryStringValue(HKCU, WebView2, 'pv', V)) and (V <> '') and (V <> '0.0.0.0');
end;

procedure InitializeWizard;
begin
  Fetch := CreateDownloadPage('Getting one more part', 'Starzline needs Microsoft WebView2 to show web pages. This PC doesn''t have it yet.', nil);
end;

{ Only runs what Microsoft has signed. }
function FromMicrosoft(F: String): Boolean;
var Code: Integer;
begin
  StringChangeEx(F, '''', '''''', True); { a user name can have an apostrophe }
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), '-NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$s = Get-AuthenticodeSignature -LiteralPath ''' + F + '''; if ($s.Status -eq ''Valid'' -and $s.SignerCertificate.Subject -match ''O=Microsoft Corporation'') { exit 0 } exit 1"', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Code: Integer;
begin
  Result := '';
  if HasWebView2 then exit;
  Fetch.Clear;
  Fetch.Add('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'MicrosoftEdgeWebview2Setup.exe', '');
  Fetch.Show;
  try
    try
      Fetch.Download;
      if not FromMicrosoft(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe')) then RaiseException('The WebView2 download is not signed by Microsoft');
      Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_SHOW, ewWaitUntilTerminated, Code);
    except
      Log(GetExceptionMessage);
    end;
  finally
    Fetch.Hide;
  end;
  if not HasWebView2 then Result := 'Microsoft WebView2 couldn''t be installed. Check your internet connection and run this setup again.';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var Data: String;
begin
  Data := ExpandConstant('{localappdata}\Starzline');
  if (Step = usPostUninstall) and DirExists(Data) then
    if SuppressibleMsgBox('Also delete your Starzline bookmarks, history, settings and sign-ins from this PC?' + #13#10#13#10 + 'Choose No if you might install Starzline again.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Data, True, True, True);
end;
