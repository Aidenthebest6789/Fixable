; Fixable's original orange/navy branded installer, built by Inno Setup 6.
; AppVersion is supplied by build-installer.ps1. Keep AppId and install location stable.
#ifndef AppVersion
  #error "Build using build-installer.ps1; AppVersion is required."
#endif
#define AppName "Fixable"
#define AppMutexName "Global\Fixable-Application-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE"
[Setup]
AppId={{82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Fixable
AppPublisherURL=https://github.com/Aidenthebest6789/Fixable
AppSupportURL=https://github.com/Aidenthebest6789/Fixable/issues
AppUpdatesURL=https://github.com/Aidenthebest6789/Fixable/releases
DefaultDirName={autopf64}\Fixable
DefaultGroupName=Fixable
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\release-dist
OutputBaseFilename=Fixable-Setup-v{#AppVersion}
SetupIconFile=..\src-tauri\icons\fixable.ico
UninstallDisplayIcon={app}\fixable.exe
WizardStyle=modern
DisableWelcomePage=no
WizardImageFile=wizard.bmp
WizardSmallImageFile=wizard-small.bmp
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no
SetupMutex=Global\Fixable-Installer-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE
DisableStartupPrompt=yes
AllowNoIcons=yes
ChangesEnvironment=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "..\src-tauri\target\x86_64-pc-windows-msvc\release\fixable.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Fixable"; Filename: "{app}\fixable.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Fixable"; Filename: "{app}\fixable.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKLM64; Subkey: "SOFTWARE\Fixable\Installation"; ValueType: string; ValueName: "InstallerKind"; ValueData: "inno-v1"; Flags: uninsdeletevalue uninsdeletekeyifempty

; Fresh installs do not automatically start the elevated application.
; In-app updates restart through CurStepChanged after successful setup.

[UninstallDelete]
Type: files; Name: "{app}\.fixable-update-*.exe"

[Messages]
WelcomeLabel1=Welcome to Fixable
WelcomeLabel2=Install a lightweight Windows PC care app. Fixable has no background service or automatic startup.%n%nSetup installs Fixable into Program Files and creates a Start menu shortcut.
FinishedHeadingLabel=Fixable is ready
FinishedLabel=Fixable has been installed on your PC. Open Fixable from the Start menu. Use Software updates to install future releases.
ClickFinish=Click Finish to close Setup.

[Code]
const
  WebView2ClientKey = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function GetFileAttributesW(FileName: string): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function IsFixableUpdate: Boolean;
begin
  Result := ExpandConstant('{param:FIXABLEUPDATE|0}') = '1';
end;

function IsFixableRunning: Boolean;
begin
  Result := CheckForMutexes('{#AppMutexName}');
end;

function WebView2Present: Boolean;
var V: String;
begin
  Result := False;
  if RegQueryStringValue(HKLM32, WebView2ClientKey, 'pv', V) then
    Result := (V <> '') and (V <> '0.0.0.0');
  if not Result then
    if RegQueryStringValue(HKCU, WebView2ClientKey, 'pv', V) then
      Result := (V <> '') and (V <> '0.0.0.0');
end;

function InitializeSetup: Boolean;
var I: Integer;
begin
  Result := False;
  if IsFixableUpdate then begin
    I := 0;
    while IsFixableRunning and (I < 200) do begin
      Sleep(150);
      I := I + 1;
    end;
  end;
  if IsFixableRunning then begin
    SuppressibleMsgBox('Close Fixable and finish any maintenance operations before installing. Setup will not force-close it.', mbError, MB_OK, IDOK);
    Exit;
  end;
  if FileExists(ExpandConstant('{autopf64}\Fixable\uninstall.exe')) then begin
    SuppressibleMsgBox('An older Tauri/NSIS installation was found. Uninstall that version using Windows Installed apps, then run this installer again.', mbError, MB_OK, IDOK);
    Exit;
  end;
  if not WebView2Present then begin
    SuppressibleMsgBox('Microsoft Edge WebView2 Runtime is required. Install the free Evergreen Runtime from https://developer.microsoft.com/microsoft-edge/webview2/ and run Setup again.', mbError, MB_OK, IDOK);
    Exit;
  end;
  Result := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Attributes: LongWord;
begin
  Result := '';
  if CompareText(WizardDirValue, ExpandConstant('{autopf64}\Fixable')) <> 0 then begin
    Result := 'Fixable requires the protected Program Files\Fixable location. Do not override the install directory.';
    Exit;
  end;
  Attributes := GetFileAttributesW(WizardDirValue);
  if (Attributes <> $FFFFFFFF) and ((Attributes and $400) <> 0) then begin
    Result := 'The installation folder is a reparse point. Setup refuses to install there.';
    Exit;
  end;
  if IsFixableRunning then
    Result := 'Fixable is running. Close it before continuing.';
end;

procedure InitializeWizard;
begin
  WizardForm.WelcomeLabel1.Font.Color := $003A6BF2;
  WizardForm.FinishedHeadingLabel.Font.Color := $003A6BF2;
end;

function InitializeUninstall: Boolean;
begin
  Result := not IsFixableRunning;
  if not Result then
    SuppressibleMsgBox('Close Fixable before uninstalling. Ongoing repairs will not be interrupted.', mbError, MB_OK, IDOK);
end;

// Relaunch only when an in-app silent update completes successfully.
// ShellExec lets Windows handle the executable's existing elevation manifest.
// A failed or declined launch does not invalidate the completed installation.
procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if CurStep <> ssDone then
    Exit;
  if not IsFixableUpdate then
    Exit;
  if not WizardSilent then
    Exit;

  if not ShellExec(
    'open',
    ExpandConstant('{app}\fixable.exe'),
    '',
    ExpandConstant('{app}'),
    SW_SHOWNORMAL,
    ewNoWait,
    ResultCode
  ) then
    Log('Fixable automatic restart failed (' + IntToStr(ResultCode) +
      '): ' + SysErrorMessage(ResultCode) +
      '. Open Fixable from the Start menu.');
end;