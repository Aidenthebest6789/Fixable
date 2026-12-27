// Shared native layout helpers and scroll-to-bottom consent controls.
function GetScrollInfoNative(hWnd: HWND; nBar: Integer; var Info: TFixableScrollInfo): Integer;
  external 'GetScrollInfo@user32.dll stdcall';

function NewFixableForm(Width, Height: Integer; Caption: String): TSetupForm;
begin
#if VER >= EncodeVer(6,6,0,0)
  Result := CreateCustomForm(Width, Height, True, True);
#else
  Result := CreateCustomForm;
  Result.ClientWidth := ScaleX(Width);
  Result.ClientHeight := ScaleY(Height);
#endif
  Result.Caption := Caption;
  Result.BorderStyle := bsDialog;
  Result.Position := poScreenCenter;
end;

function AddFixableLabel(Owner: TComponent; Parent: TWinControl;
  X, Y, W, H, FontSize: Integer; Caption: String; IsHeading: Boolean): TNewStaticText;
begin
  Result := TNewStaticText.Create(Owner);
  Result.Parent := Parent;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.SetBounds(X, Y, W, H);
  Result.Caption := Caption;
  Result.Font.Size := FontSize;
  if IsHeading then begin
    Result.Font.Style := [fsBold];
    Result.Font.Color := $00433123;
  end;
end;

function AddFixableButton(Owner: TComponent; Parent: TWinControl;
  X, Y, W, H: Integer; Caption: String; ModalValue: Integer): TNewButton;
begin
  Result := TNewButton.Create(Owner);
  Result.Parent := Parent;
  Result.SetBounds(X, Y, W, H);
  Result.Caption := Caption;
  Result.ModalResult := ModalValue;
end;

procedure AddBrandStripe(Owner: TComponent; Parent: TWinControl);
var Stripe: TPanel;
begin
  Stripe := TPanel.Create(Owner);
  Stripe.Parent := Parent;
  Stripe.SetBounds(0, 0, Parent.ClientWidth, ScaleY(5));
  Stripe.Anchors := [akLeft, akTop, akRight];
  Stripe.BevelOuter := bvNone;
  Stripe.Caption := '';
  Stripe.Enabled := False;
  Stripe.Color := $00416DF5;
  Stripe.ParentBackground := False;
end;

function MemoAtBottom(Memo: TNewMemo): Boolean;
var Info: TFixableScrollInfo;
begin
  // Win32 SCROLLINFO has seven 32-bit fields; works with 32/64-bit Setup.
  Info.cbSize := 28;
  Info.fMask := 7; // SIF_RANGE | SIF_PAGE | SIF_POS
  Info.nMin := 0;
  Info.nMax := 0;
  Info.nPage := 0;
  Info.nPos := 0;
  Info.nTrackPos := 0;
  Result := False;
  if GetScrollInfoNative(Memo.Handle, 1, Info) <> 0 then begin
    if Info.nPage > 0 then
      Result := Info.nPos + Integer(Info.nPage) >= Info.nMax + 1
    else
      Result := Info.nPos >= Info.nMax;
  end;
end;

procedure ValidateTermsClick(Agree: TNewCheckBox; Memo: TNewMemo;
  HintLabel: TNewStaticText; var ReachedEnd: Boolean);
begin
  if not Agree.Checked then Exit;
  if MemoAtBottom(Memo) then ReachedEnd := True;
  if not ReachedEnd then begin
    Agree.Checked := False;
    HintLabel.Caption := 'Scroll to END OF TERMS before accepting. Use Ctrl+End in the document if preferred.';
  end else
    HintLabel.Caption := 'Terms accepted. You can continue.';
end;

procedure TermsAgreeClick(Sender: TObject);
begin
  ValidateTermsClick(TermsAgree, TermsMemo, TermsHint, TermsReachedEnd);
end;

procedure UpdateTermsAgreeClick(Sender: TObject);
begin
  ValidateTermsClick(UpdateTermsAgree, UpdateTermsMemo, UpdateTermsHint, UpdateTermsReachedEnd);
end;

procedure CreateTermsControls(Owner: TComponent; Parent: TWinControl;
  LeftPos, TopPos, W, H: Integer; var Memo: TNewMemo;
  var Agree: TNewCheckBox; var HintLabel: TNewStaticText);
begin
  Memo := TNewMemo.Create(Owner);
  Memo.Parent := Parent;
  Memo.SetBounds(LeftPos, TopPos, W, H - ScaleY(66));
  Memo.ReadOnly := True;
  Memo.WordWrap := True;
  Memo.ScrollBars := ssVertical;
  Memo.TabStop := True;
  Memo.Lines.LoadFromFile(ExpandConstant('{tmp}\Terms-of-Service.txt'));
  Memo.SelStart := 0;
  Agree := TNewCheckBox.Create(Owner);
  Agree.Parent := Parent;
  Agree.SetBounds(LeftPos, Memo.Top + Memo.Height + ScaleY(8), W, ScaleY(20));
  Agree.Caption := 'I agree to the Terms of Service';
  Agree.Checked := False;
  HintLabel := AddFixableLabel(Owner, Parent, LeftPos, Agree.Top + ScaleY(22), W,
    ScaleY(30), 9, 'Read and scroll to the bottom before agreeing.', False);
end;

procedure InitializeTermsPage;
begin
  // Extract only the text (placed first in the installer data), not the app.
  ExtractTemporaryFile('Terms-of-Service.txt');
  TermsAccepted := False;
  TermsReachedEnd := False;
  TermsPage := CreateCustomPage(wpWelcome, 'Terms of Service',
    'Review the agreement before installing Fixable.');
  CreateTermsControls(WizardForm, TermsPage.Surface, 0, 0, TermsPage.SurfaceWidth,
    TermsPage.SurfaceHeight, TermsMemo, TermsAgree, TermsHint);
  TermsAgree.OnClick := @TermsAgreeClick;
end;

function PriorTermsAccepted: Boolean;
var Stored: String;
begin
  Result := False;
  if RegQueryStringValue(HKLM64, 'SOFTWARE\Fixable\Installation', 'TermsSha256', Stored) then
    Result := CompareText(Stored, '{#TermsDigest}') = 0;
end;

function RecordTermsAcceptance: Boolean;
begin
  Result := TermsAccepted;
end;

function ShowUpdateTerms: Boolean;
var Dialog: TSetupForm; ContinueButton, CancelButton: TNewButton;
begin
  Result := False;
  UpdateTermsReachedEnd := False;
  Dialog := NewFixableForm(510, 440, 'Fixable - Updated Terms of Service');
  try
    AddBrandStripe(Dialog, Dialog);
    AddFixableLabel(Dialog, Dialog, ScaleX(20), ScaleY(20), Dialog.ClientWidth-ScaleX(40),
      ScaleY(30), 16, 'Review the Terms of Service', True);
    AddFixableLabel(Dialog, Dialog, ScaleX(20), ScaleY(54), Dialog.ClientWidth-ScaleX(40),
      ScaleY(32), 9, 'Your Fixable update requires acceptance of the current terms.', False);
    CreateTermsControls(Dialog, Dialog, ScaleX(20), ScaleY(92), Dialog.ClientWidth-ScaleX(40),
      Dialog.ClientHeight - ScaleY(148), UpdateTermsMemo, UpdateTermsAgree, UpdateTermsHint);
    UpdateTermsAgree.OnClick := @UpdateTermsAgreeClick;
    ContinueButton := AddFixableButton(Dialog, Dialog, Dialog.ClientWidth-ScaleX(244),
      Dialog.ClientHeight-ScaleY(44), ScaleX(114), ScaleY(30), 'Continue update', mrOk);
    CancelButton := AddFixableButton(Dialog, Dialog, Dialog.ClientWidth-ScaleX(122),
      Dialog.ClientHeight-ScaleY(44), ScaleX(102), ScaleY(30), 'Cancel', mrCancel);
    CancelButton.Cancel := True;
    ContinueButton.Default := True;
    while Dialog.ShowModal = mrOk do begin
      if UpdateTermsAgree.Checked and UpdateTermsReachedEnd then begin
        Result := True;
        Exit;
      end;
      MsgBox('Scroll to the end of the Terms of Service and select I agree to continue.',
        mbInformation, MB_OK);
    end;
  finally
    Dialog.Free;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if WizardSilent then Exit;
  if CurPageID = TermsPage.ID then begin
    TermsAccepted := TermsAgree.Checked and TermsReachedEnd;
    if not TermsAccepted then begin
      MsgBox('Scroll to END OF TERMS, then select I agree to the Terms of Service.', mbInformation, MB_OK);
      Result := False;
    end;
  end;
end;

function EnsureTermsAcceptance: Boolean;
begin
  if WizardSilent then begin
    TermsAccepted := PriorTermsAccepted;
    // Existing in-app updates receive an explicit consent dialog only when the
    // exact agreement hash changes. Do not silently accept new legal terms.
    if (not TermsAccepted) and IsFixableUpdate then
      TermsAccepted := ShowUpdateTerms;
  end else
    TermsAccepted := TermsAgree.Checked and TermsReachedEnd;
  Result := TermsAccepted;
end;
