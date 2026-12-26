; Builds the one file people need: Starzline-Setup-<version>.exe. Run through tools/release.ps1.
; Installs for the current person only, so Windows never asks for an administrator.
#ifndef Version
  #define Version "1.0.0"
#endif
#define Bin "..\src\Starzline\bin\Release"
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
AppMutex=StarzlineBrowserRunning
ChangesAssociations=yes

[Tasks]
Name: desktop; Description: "Put a shortcut on the desktop"

[Files]
Source: "{#Bin}\Starzline.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\Starzline.exe.config"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\Microsoft.Web.WebView2.Core.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\Newtonsoft.Json.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\shield\*"; DestDir: "{app}\shield"; Flags: ignoreversion recursesubdirs
Source: "..\THIRD-PARTY.md"; DestDir: "{app}"; DestName: "Licences.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Starzline"; Filename: "{app}\Starzline.exe"; AppUserModelID: "Starzline.Browser"
Name: "{autodesktop}\Starzline"; Filename: "{app}\Starzline.exe"; Tasks: desktop; AppUserModelID: "Starzline.Browser"

[Registry]
; tells Windows that Starzline can be chosen as the default browser; it doesn't make it the default
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML"; ValueType: string; ValueData: "Starzline document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML\DefaultIcon"; ValueType: string; ValueData: "{app}\Starzline.exe,0"
Root: HKCU; Subkey: "Software\Classes\StarzlineHTML\shell\open\command"; ValueType: string; ValueData: """{app}\Starzline.exe"" ""%1"""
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
var Fetch: TDownloadWizardPage;

function HasWebView2: Boolean;
var V: String;
begin
  Result := (RegQueryStringValue(HKLM32, WebView2, 'pv', V) or RegQueryStringValue(HKCU, WebView2, 'pv', V)) and (V <> '') and (V <> '0.0.0.0');
end;

procedure InitializeWizard;
begin
  Fetch := CreateDownloadPage('Getting one more part', 'Starzline needs Microsoft WebView2 to show web pages. This PC doesn''t have it yet.', nil);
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
