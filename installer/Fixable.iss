; Fixable branded installer and local repair, built by Inno Setup 6.
; AppVersion is supplied by build-installer.ps1. Keep AppId and install location stable.
#ifndef AppVersion
  #error "Build using build-installer.ps1; AppVersion is required."
#endif
#define AppName "Fixable"
#define AppMutexName "Global\Fixable-Application-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE"
#define InstallerMutexName "Global\Fixable-Installer-82BD7EA3-A1C8-4D6A-8816-39F2FCB20DCE"
#define AppExeSource "..\src-tauri\target\x86_64-pc-windows-msvc\release\fixable.exe"
#define AppExeDigest GetSHA256OfFile(AddBackslash(SourcePath) + AppExeSource)
#define TermsDigest GetSHA256OfFile(AddBackslash(SourcePath) + "Terms-of-Service.txt")
#define LogoDigest GetSHA256OfFile(AddBackslash(SourcePath) + "wizard-small.bmp")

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
OutputBaseFilename=Fixable-Setup
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=Fixable
VersionInfoProductVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
#ifdef SignPathUninstallerDir
SignedUninstaller=yes
SignedUninstallerDir={#SignPathUninstallerDir}
#endif
SetupIconFile=..\src-tauri\icons\fixable.ico
UninstallDisplayIcon={app}\fixable.exe
WizardStyle=modern
WizardSizePercent=115,115
DisableWelcomePage=no
WizardImageFile=wizard.bmp
WizardSmallImageFile=wizard-small.bmp
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no
SetupMutex={#InstallerMutexName}
DisableStartupPrompt=yes
AllowNoIcons=yes
ChangesEnvironment=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
; Terms are stored first for fast, consent-only extraction before any install.
Source: "Terms-of-Service.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release-dist\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "wizard-small.bmp"; DestDir: "{app}"; DestName: "maintenance-logo.bmp"; Flags: ignoreversion
Source: "{#AppExeSource}"; DestDir: "{app}"; Flags: ignoreversion
; Compressed duplicates are installed in protected Program Files for offline repair.
Source: "{#AppExeSource}"; DestDir: "{app}"; DestName: ".fixable-repair-app.bin"; Flags: ignoreversion
Source: "Terms-of-Service.txt"; DestDir: "{app}"; DestName: ".fixable-repair-terms.bin"; Flags: ignoreversion
Source: "wizard-small.bmp"; DestDir: "{app}"; DestName: ".fixable-repair-logo.bin"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Fixable"; Filename: "{app}\fixable.exe"; WorkingDir: "{app}"
Name: "{autoprograms}\Fixable - Uninstall or Repair"; Filename: "{uninstallexe}"; WorkingDir: "{app}"
Name: "{autodesktop}\Fixable"; Filename: "{app}\fixable.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKLM64; Subkey: "SOFTWARE\Fixable\Installation"; ValueType: string; ValueName: "InstallerKind"; ValueData: "inno-v1"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKLM64; Subkey: "SOFTWARE\Fixable\Installation"; ValueType: dword; ValueName: "AutoInstallUpdates"; ValueData: "0"; Flags: createvalueifdoesntexist uninsdeletevalue uninsdeletekeyifempty
Root: HKLM64; Subkey: "SOFTWARE\Fixable\Installation"; ValueType: string; ValueName: "TermsSha256"; ValueData: "{#TermsDigest}"; Flags: uninsdeletevalue uninsdeletekeyifempty; Check: RecordTermsAcceptance

; Fresh installs do not automatically start the elevated application.
; In-app updates restart through CurStepChanged after successful setup.

[UninstallDelete]
Type: files; Name: "{app}\.fixable-update-*.exe"
Type: files; Name: "{app}\.fixable-repair-stage.tmp"

[Messages]
WelcomeLabel1=Welcome to Fixable
WelcomeLabel2=Your Windows PC care toolkit.%n%nFixable brings cleanup, storage, performance and system repair tools into one app. Review the Terms of Service to get started.%n%nNo background service or automatic startup is installed.
FinishedHeadingLabel=Fixable is ready
FinishedLabel=Fixable has been installed on your PC.%n%nOpen Fixable from Start to get started. For maintenance, search for Fixable - Uninstall or Repair in the Start menu.
ClickFinish=Click Finish to close Setup.

[Code]
const
  WebView2ClientKey = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

type
  TFixableScrollInfo = record
    cbSize: Cardinal;
    fMask: Cardinal;
    nMin: Integer;
    nMax: Integer;
    nPage: Cardinal;
    nPos: Integer;
    nTrackPos: Integer;
  end;

var
  TermsPage: TWizardPage;
  TermsMemo, UpdateTermsMemo: TNewMemo;
  TermsAgree, UpdateTermsAgree: TNewCheckBox;
  TermsHint, UpdateTermsHint: TNewStaticText;
  TermsReachedEnd, UpdateTermsReachedEnd, TermsAccepted: Boolean;
  MaintenanceMutex, MaintenanceAppMutex: THandle;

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

#include "InstallerTerms.iss"
#include "Maintenance.iss"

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
  if IsFixableRunning then begin
    Result := 'Fixable is running. Close it before continuing.';
    Exit;
  end;
  if not EnsureTermsAcceptance then
    Result := 'The current Terms of Service have not been accepted. Reopen the installer interactively to review and accept them.';
end;

procedure InitializeWizard;
begin
  WizardForm.WelcomeLabel1.Font.Color := $00433123;
  WizardForm.FinishedHeadingLabel.Font.Color := $00433123;
  WizardForm.PageNameLabel.Font.Color := $00433123;
  WizardForm.PageNameLabel.Font.Style := [fsBold];
  AddBrandStripe(WizardForm, WizardForm.MainPanel);
  InitializeTermsPage;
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

  if not ExecAsOriginalUser(
    ExpandConstant('{win}\explorer.exe'),
    '"' + ExpandConstant('{app}\fixable.exe') + '"',
    ExpandConstant('{app}'),
    SW_SHOWNORMAL,
    ewNoWait,
    ResultCode
  ) then
    Log('Fixable automatic restart failed (' + IntToStr(ResultCode) +
      '): ' + SysErrorMessage(ResultCode) +
      '. Open Fixable from the Start menu.');
end;