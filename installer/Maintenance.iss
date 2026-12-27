// Branded, offline maintenance for the installed Fixable payload.
// Never execute or download a recovery file. Verify both source and staging bytes.
function CreateMutexNative(Attributes: THandle; InitialOwner: Integer; Name: String): THandle;
  external 'CreateMutexW@kernel32.dll stdcall';
function CloseHandleNative(Handle: THandle): Integer;
  external 'CloseHandle@kernel32.dll stdcall';
function MoveFileExNative(Existing, NewName: String; Flags: Cardinal): Integer;
  external 'MoveFileExW@kernel32.dll stdcall';

function AcquireExclusiveMutex(Name: String): THandle;
var Handle: THandle; ErrorCode: Integer;
begin
  Result := 0;
  Handle := CreateMutexNative(0, 0, Name);
  ErrorCode := DLLGetLastError;
  if Handle = 0 then Exit;
  if ErrorCode = 183 then begin
    CloseHandleNative(Handle);
    Exit;
  end;
  Result := Handle;
end;

procedure ReleaseMaintenanceLocks;
begin
  if MaintenanceAppMutex <> 0 then begin
    CloseHandleNative(MaintenanceAppMutex);
    MaintenanceAppMutex := 0;
  end;
  if MaintenanceMutex <> 0 then begin
    CloseHandleNative(MaintenanceMutex);
    MaintenanceMutex := 0;
  end;
end;

function PlainFile(Path: String): Boolean;
var Attr: Cardinal;
begin
  Attr := GetFileAttributesW(Path);
  Result := (Attr <> $FFFFFFFF) and ((Attr and $410) = 0);
end;

function PlainDirectory(Path: String): Boolean;
var Attr: Cardinal;
begin
  Attr := GetFileAttributesW(Path);
  Result := (Attr <> $FFFFFFFF) and ((Attr and $10) <> 0) and ((Attr and $400) = 0);
end;

function SafeInstallRoot: Boolean;
var Path, Parent: String;
begin
  Path := ExpandConstant('{app}');
  Result := False;
  if CompareText(Path, ExpandConstant('{autopf64}\Fixable')) <> 0 then Exit;
  // Reject redirected folders, including every existing ancestor.
  repeat
    if not PlainDirectory(Path) then Exit;
    Parent := ExtractFileDir(Path);
    if (Parent = '') or (CompareText(Parent, Path) = 0) then Break;
    Path := Parent;
  until False;
  Result := True;
end;

function VerifiedFile(Path, Digest: String): Boolean;
begin
  Result := False;
  if not PlainFile(Path) then Exit;
  try
    Result := CompareText(GetSHA256OfFile(Path), Digest) = 0;
  except
    Log('Could not verify ' + Path + ': ' + GetExceptionMessage);
  end;
end;

function RestoreVerifiedFile(Source, Destination, Digest: String): Boolean;
var Stage: String; Attr: Cardinal; Created: Boolean;
begin
  Result := False;
  Created := False;
  if not SafeInstallRoot then Exit;
  if not VerifiedFile(Source, Digest) then Exit;
  Attr := GetFileAttributesW(Destination);
  if (Attr <> $FFFFFFFF) and ((Attr and $410) <> 0) then Exit;
  // Fixed staging file in the protected installation folder. Never overwrite
  // an existing staging path or copy from a junction/symlink.
  Stage := ExpandConstant('{app}\.fixable-repair-stage.tmp');
  if GetFileAttributesW(Stage) <> $FFFFFFFF then Exit;
  try
    if not FileCopy(Source, Stage, True) then Exit;
    Created := True;
    if not VerifiedFile(Stage, Digest) then Exit;
    // Replace the destination only after the copy has been fully verified.
    // MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH.
    if MoveFileExNative(Stage, Destination, $9) = 0 then begin
      Log('Fixable repair replace failed: ' + SysErrorMessage(DLLGetLastError));
      Exit;
    end;
    Created := False;
    Result := VerifiedFile(Destination, Digest);
  finally
    if Created and PlainFile(Stage) then DeleteFile(Stage);
  end;
end;

function RepairPair(MainName, BackupName, Digest: String;
  var Repaired, Failed: Integer): String;
var MainPath, BackupPath: String; MainOK, BackupOK: Boolean;
begin
  MainPath := ExpandConstant('{app}\') + MainName;
  BackupPath := ExpandConstant('{app}\') + BackupName;
  MainOK := VerifiedFile(MainPath, Digest);
  BackupOK := VerifiedFile(BackupPath, Digest);
  if MainOK and BackupOK then begin
    Result := MainName + ': healthy (recovery copy also verified).';
    Exit;
  end;
  if MainOK then begin
    if RestoreVerifiedFile(MainPath, BackupPath, Digest) then begin
      Repaired := Repaired + 1;
      Result := MainName + ': recovery copy restored and verified.';
      Exit;
    end;
  end else if BackupOK then begin
    if RestoreVerifiedFile(BackupPath, MainPath, Digest) then begin
      Repaired := Repaired + 1;
      Result := MainName + ': repaired and verified.';
      Exit;
    end;
  end;
  Failed := Failed + 1;
  Result := MainName + ': unable to repair from a verified local copy.';
end;

procedure AddMaintenanceHeader(Dialog: TSetupForm; Title, Detail: String);
var Picture: TBitmapImage; LogoPath: String; TextLeft: Integer;
begin
  AddBrandStripe(Dialog, Dialog);
  TextLeft := ScaleX(22);
  LogoPath := ExpandConstant('{app}\maintenance-logo.bmp');
  if SafeInstallRoot and VerifiedFile(LogoPath, '{#LogoDigest}') then begin
    Picture := TBitmapImage.Create(Dialog);
    Picture.Parent := Dialog;
    Picture.SetBounds(ScaleX(22), ScaleY(19), ScaleX(56), ScaleY(56));
    Picture.Stretch := True;
    Picture.Bitmap.LoadFromFile(LogoPath);
    TextLeft := ScaleX(92);
  end;
  AddFixableLabel(Dialog, Dialog, TextLeft, ScaleY(20), Dialog.ClientWidth-TextLeft-ScaleX(20),
    ScaleY(30), 17, Title, True);
  AddFixableLabel(Dialog, Dialog, TextLeft, ScaleY(54), Dialog.ClientWidth-TextLeft-ScaleX(20),
    ScaleY(40), 9, Detail, False);
end;

function ShowMaintenanceChoices: Integer;
var Dialog: TSetupForm; UninstallButton, RepairButton, CancelButton: TNewButton;
begin
  Dialog := NewFixableForm(490, 310, 'Fixable Maintenance');
  try
    AddMaintenanceHeader(Dialog, 'Manage Fixable', 'Keep, repair or remove Fixable from this computer.');
    UninstallButton := AddFixableButton(Dialog, Dialog, ScaleX(22), ScaleY(101),
      Dialog.ClientWidth-ScaleX(44), ScaleY(42), 'Uninstall Fixable', mrYes);
    UninstallButton.Font.Size := 11;
    AddFixableLabel(Dialog, Dialog, ScaleX(28), ScaleY(149), Dialog.ClientWidth-ScaleX(56),
      ScaleY(31), 9, 'Remove the application and its installed shortcuts.', False);
    RepairButton := AddFixableButton(Dialog, Dialog, ScaleX(22), ScaleY(185),
      Dialog.ClientWidth-ScaleX(44), ScaleY(42), 'Repair Fixable', mrRetry);
    RepairButton.Font.Size := 11;
    AddFixableLabel(Dialog, Dialog, ScaleX(28), ScaleY(233), Dialog.ClientWidth-ScaleX(56),
      ScaleY(30), 9, 'Check installed files and restore verified copies. Your settings stay intact.', False);
    CancelButton := AddFixableButton(Dialog, Dialog, Dialog.ClientWidth-ScaleX(120),
      Dialog.ClientHeight-ScaleY(40), ScaleX(100), ScaleY(29), 'Cancel', mrCancel);
    CancelButton.Cancel := True;
    CancelButton.Default := True;
    Result := Dialog.ShowModal;
  finally
    Dialog.Free;
  end;
end;

procedure ShowRepairReport;
var Dialog: TSetupForm; Report: TNewMemo; Repaired, Failed: Integer;
    Summary, Details: String; DoneButton: TNewButton;
begin
  Repaired := 0;
  Failed := 0;
  Details := '';
  if not SafeInstallRoot then begin
    Failed := 1;
    Details := 'Repair stopped: Fixable is not in its normal protected installation directory.';
  end else begin
    Details := RepairPair('fixable.exe', '.fixable-repair-app.bin', '{#AppExeDigest}', Repaired, Failed) + #13#10#13#10;
    Details := Details + RepairPair('Terms-of-Service.txt', '.fixable-repair-terms.bin', '{#TermsDigest}', Repaired, Failed) + #13#10#13#10;
    Details := Details + RepairPair('maintenance-logo.bmp', '.fixable-repair-logo.bin', '{#LogoDigest}', Repaired, Failed);
  end;
  if Failed > 0 then begin
    Summary := 'Repair needs attention';
    Details := Details + #13#10#13#10 + 'Close this window and run the official latest installer to repair the remaining files. No unverified files were installed.' + #13#10 +
      'https://github.com/Aidenthebest6789/Fixable/releases/latest/download/Fixable-Setup.exe';
  end else if Repaired > 0 then
    Summary := 'Repair complete'
  else
    Summary := 'Fixable is healthy';

  Dialog := NewFixableForm(490, 330, 'Fixable - Repair results');
  try
    AddMaintenanceHeader(Dialog, Summary, IntToStr(Repaired) + ' restored; ' + IntToStr(Failed) + ' require attention.');
    Report := TNewMemo.Create(Dialog);
    Report.Parent := Dialog;
    Report.SetBounds(ScaleX(22), ScaleY(100), Dialog.ClientWidth-ScaleX(44), Dialog.ClientHeight-ScaleY(155));
    Report.ReadOnly := True;
    Report.WordWrap := True;
    Report.ScrollBars := ssVertical;
    Report.Text := Details;
    Report.SelStart := 0;
    DoneButton := AddFixableButton(Dialog, Dialog, Dialog.ClientWidth-ScaleX(122),
      Dialog.ClientHeight-ScaleY(42), ScaleX(100), ScaleY(30), 'Done', mrOk);
    DoneButton.Default := True;
    DoneButton.Cancel := True;
    Dialog.ShowModal;
  finally
    Dialog.Free;
  end;
end;

function InitializeUninstall: Boolean;
var Choice: Integer;
begin
  Result := False;
  MaintenanceMutex := AcquireExclusiveMutex('{#InstallerMutexName}');
  if MaintenanceMutex = 0 then begin
    SuppressibleMsgBox('Close the other Fixable installer or maintenance window first.', mbError, MB_OK, IDOK);
    Exit;
  end;
  try
    // The Rust app uses the same named mutex. Holding it prevents a new
    // instance from starting while the app files are being replaced or removed.
    MaintenanceAppMutex := AcquireExclusiveMutex('{#AppMutexName}');
    if MaintenanceAppMutex = 0 then begin
      SuppressibleMsgBox('Close Fixable before repair or uninstall. Active operations will not be interrupted.', mbError, MB_OK, IDOK);
      Exit;
    end;
    // Preserve standard unattended uninstall semantics.
    if UninstallSilent then begin
      Result := True;
      Exit;
    end;
    Choice := ShowMaintenanceChoices;
    if Choice = mrYes then begin
      // Continue into the normal Inno uninstall confirmation and removal.
      Result := True;
      Exit;
    end;
    if Choice = mrRetry then ShowRepairReport;
    // Repair and Cancel always abort the actual uninstallation.
  finally
    if not Result then ReleaseMaintenanceLocks;
  end;
end;

procedure DeinitializeUninstall;
begin
  ReleaseMaintenanceLocks;
end;

procedure InitializeUninstallProgressForm;
begin
  UninstallProgressForm.Caption := 'Uninstall Fixable';
  UninstallProgressForm.PageNameLabel.Font.Color := $00433123;
  UninstallProgressForm.PageNameLabel.Font.Style := [fsBold];
  AddBrandStripe(UninstallProgressForm, UninstallProgressForm.MainPanel);
end;
