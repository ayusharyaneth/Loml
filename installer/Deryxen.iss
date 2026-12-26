; Deryxen Inno Setup 6 script.
; Builds one installer per architecture. Pass the architecture on the command line:
;   ISCC.exe /DMyArch=x64   installer\Deryxen.iss
;   ISCC.exe /DMyArch=arm64 installer\Deryxen.iss
; Output:
;   dist\Deryxen-v2.21.0-x64.exe
;   dist\Deryxen-v2.21.0-arm64.exe
;
; The script expects the release binary at:
;   dist\build\<arch>\Deryxen.exe  (see scripts\build-windows.ps1)
; For x64 the binary is copied from target\x86_64-pc-windows-msvc\release\Deryxen.exe
; and for ARM64 from target\aarch64-pc-windows-msvc\release\Deryxen.exe.

#ifndef MyArch
  #define MyArch "x64"
#endif

#if MyArch == "arm64"
  #define ArchLabel "ARM64"
  #define SetupSuffix "arm64"
  #define ExeSource "..\target\aarch64-pc-windows-msvc\release\Deryxen.exe"
  #define ArchAllowed "arm64"
  #define ArchInstallMode "arm64"
  #define ArchUninstallMode "arm64"
  #define ArchArchitecturesInstallIn64BitMode "arm64"
#else
  #define ArchLabel "x64"
  #define SetupSuffix "x64"
  #define ExeSource "..\target\x86_64-pc-windows-msvc\release\Deryxen.exe"
  #define ArchAllowed "x64compatible"
  #define ArchInstallMode "x64compatible"
  #define ArchUninstallMode "x64compatible"
  #define ArchArchitecturesInstallIn64BitMode "x64compatible"
#endif

#define MyAppName "Deryxen"
#define MyAppVersion "2.21.0"
#define MyAppPublisher "Deryxen"
#define MyAppExeName "Deryxen.exe"
#define MyAppId "{{7E2B4A0F-2F4C-4C4E-9E57-2F0F1B8E5D21}"
#define MyAppURL "https://github.com/ayusharyaneth/Loml"

[Setup]
; A stable AppId ties both architectures to one Add/Remove Programs entry per install.
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} ({#ArchLabel})
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
VersionInfoVersion={#MyAppVersion}
VersionInfoDescription=Deryxen {#MyAppVersion} Setup ({#ArchLabel})
VersionInfoProductName=Deryxen
VersionInfoCompany=Deryxen
; Install per user so no elevation is needed for the installer itself. The app
; elevates when it cleans memory (manifest requireAdministrator).
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\Deryxen
DefaultGroupName=Deryxen
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableReadyPage=no
AllowNoIcons=yes
OutputDir=..\dist
OutputBaseFilename=Deryxen-v{#MyAppVersion}-{#SetupSuffix}
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} {#MyAppVersion} ({#ArchLabel})
ArchitecturesAllowed={#ArchAllowed}
ArchitecturesInstallIn64BitMode={#ArchArchitecturesInstallIn64BitMode}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark
WizardResizable=no
MinVersion=10.0.17763
; Keep user data on uninstall. Only files copied into {app} are removed.
CloseApplications=yes
RestartApplications=no
LicenseFile=..\LICENSE
InfoBeforeFile=install-notes.txt

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "launchapp"; Description: "Launch Deryxen when Setup finishes"; GroupDescription: "Finish:"; Flags: checkedonce

[Files]
Source: "{#ExeSource}"; DestDir: "{app}"; DestName: "{#MyAppExeName}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion
Source: "..\assets\fonts\OFL-Barlow.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\fonts\OFL-JetBrainsMono.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Deryxen"; Filename: "{app}\{#MyAppExeName}"; Comment: "Deryxen memory cleaner and battery monitor"
Name: "{autodesktop}\Deryxen"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon; Comment: "Deryxen memory cleaner and battery monitor"

[Run]
; Deryxen.exe requires administrator rights (manifest requireAdministrator).
; With postinstall, Setup starts the file under the original, non-elevated
; user, and CreateProcess fails with error 740. shellexec uses ShellExecute,
; which shows the normal UAC prompt and then starts the app.
Filename: "{app}\{#MyAppExeName}"; Description: "Launch Deryxen"; Flags: nowait postinstall skipifsilent shellexec; Tasks: launchapp

[UninstallDelete]
; Remove only files that Setup itself did not install inside the app folder (e.g. logs).
Type: filesandordirs; Name: "{app}\logs"
; Never delete user data here:
;   {userappdata}\Deryxen\settings.json
;   {localappdata}\Deryxen\battery.db
; are intentionally preserved by default. See installer\README-installer.md.


[Code]
const
  StepCount = 8;

var
  InstallModePage: TWizardPage;
  RadioJustForMe: TNewRadioButton;
  RadioAllUsers: TNewRadioButton;
  LblRecommended: TLabel;
  LblJustForMeDesc: TLabel;
  LblJustForMePath: TLabel;
  LblAllUsersDesc: TLabel;
  LblAllUsersPath: TLabel;
  AllUsers: Boolean;
  SidebarLabels: array[0..StepCount-1] of TLabel;
  StepNames: array[0..StepCount-1] of String;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
  end;
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
end;

procedure UpdateSidebar(ActiveIndex: Integer);
var
  i: Integer;
begin
  for i := 0 to StepCount - 1 do
  begin
    if i < ActiveIndex then
      SidebarLabels[i].Caption := '  +  ' + StepNames[i]
    else if i = ActiveIndex then
      SidebarLabels[i].Caption := '  >  ' + StepNames[i]
    else
      SidebarLabels[i].Caption := '     ' + StepNames[i];
    if i = ActiveIndex then
    begin
      SidebarLabels[i].Font.Style := [fsBold];
      SidebarLabels[i].Font.Color := clWindowText;
    end
    else if i < ActiveIndex then
    begin
      SidebarLabels[i].Font.Style := [];
      SidebarLabels[i].Font.Color := $006B3F; // dark green
    end
    else
    begin
      SidebarLabels[i].Font.Style := [];
      SidebarLabels[i].Font.Color := $00808080;
    end;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
var
  idx: Integer;
begin
  idx := -1;
  if CurPageID = wpWelcome then idx := 0
  else if CurPageID = wpLicense then idx := 1
  else if CurPageID = InstallModePage.ID then idx := 2
  else if CurPageID = wpSelectDir then idx := 3
  else if CurPageID = wpSelectTasks then idx := 4
  else if CurPageID = wpReady then idx := 5
  else if CurPageID = wpInstalling then idx := 6
  else if CurPageID = wpFinished then idx := 7;
  if idx >= 0 then
  begin
    UpdateSidebar(idx);
    if CurPageID = wpSelectDir then
    begin
      if AllUsers then
        WizardForm.DirEdit.Text := ExpandConstant('{pf}\Deryxen')
      else
        WizardForm.DirEdit.Text := ExpandConstant('{localappdata}\Programs\Deryxen');
    end;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = InstallModePage.ID then
  begin
    AllUsers := RadioAllUsers.Checked;
  end;
end;

procedure InitializeWizard();
var
  i: Integer;
  y: Integer;
  HeaderLabel: TLabel;
  SidebarW: Integer;
begin
  AllUsers := False;

  StepNames[0] := 'Welcome';
  StepNames[1] := 'License';
  StepNames[2] := 'Install mode';
  StepNames[3] := 'Location';
  StepNames[4] := 'Options';
  StepNames[5] := 'Ready';
  StepNames[6] := 'Installing';
  StepNames[7] := 'Finish';

  SidebarW := ScaleX(170);

  // Shift main content right to make room for sidebar
  WizardForm.InnerPage.Left := WizardForm.InnerPage.Left + SidebarW;
  WizardForm.InnerPage.Width := WizardForm.InnerPage.Width - SidebarW;
  WizardForm.PageNameLabel.Left := WizardForm.PageNameLabel.Left + SidebarW;
  WizardForm.PageDescriptionLabel.Left := WizardForm.PageDescriptionLabel.Left + SidebarW;
  WizardForm.PageNameLabel.Width := WizardForm.PageNameLabel.Width - SidebarW;
  WizardForm.PageDescriptionLabel.Width := WizardForm.PageDescriptionLabel.Width - SidebarW;

  HeaderLabel := TLabel.Create(WizardForm);
  HeaderLabel.Parent := WizardForm;
  HeaderLabel.Left := ScaleX(16);
  HeaderLabel.Top := ScaleY(46);
  HeaderLabel.Caption := 'Setup steps';
  HeaderLabel.Font.Style := [fsBold];
  HeaderLabel.Font.Size := 10;
  HeaderLabel.Font.Color := $00808080;

  for i := 0 to StepCount - 1 do
  begin
    SidebarLabels[i] := TLabel.Create(WizardForm);
    SidebarLabels[i].Parent := WizardForm;
    SidebarLabels[i].Left := ScaleX(16);
    SidebarLabels[i].Top := ScaleY(72) + i * ScaleY(22);
    SidebarLabels[i].Width := SidebarW - ScaleX(20);
    SidebarLabels[i].Caption := '     ' + StepNames[i];
    SidebarLabels[i].Font.Size := 9;
  end;

  // Install mode page
  InstallModePage := CreateCustomPage(wpWelcome,
    'Choose how to install',
    'You can change this later by reinstalling.');

  y := ScaleY(4);

  RadioJustForMe := TNewRadioButton.Create(WizardForm);
  RadioJustForMe.Parent := InstallModePage.Surface;
  RadioJustForMe.Left := ScaleX(0);
  RadioJustForMe.Top := y;
  RadioJustForMe.Width := ScaleX(420);
  RadioJustForMe.Height := ScaleY(18);
  RadioJustForMe.Caption := 'Just for me';
  RadioJustForMe.Font.Style := [fsBold];
  RadioJustForMe.Checked := True;

  LblRecommended := TLabel.Create(InstallModePage.Surface);
  LblRecommended.Parent := InstallModePage.Surface;
  LblRecommended.Left := ScaleX(130);
  LblRecommended.Top := y + ScaleY(2);
  LblRecommended.Caption := 'Recommended';
  LblRecommended.Font.Color := $00808080;
  LblRecommended.Font.Style := [fsItalic];

  y := y + ScaleY(20);
  LblJustForMeDesc := TLabel.Create(InstallModePage.Surface);
  LblJustForMeDesc.Parent := InstallModePage.Surface;
  LblJustForMeDesc.Left := ScaleX(20);
  LblJustForMeDesc.Top := y;
  LblJustForMeDesc.Caption := 'No administrator permission needed. Only your account can use Deryxen.';
  LblJustForMeDesc.AutoSize := False;
  LblJustForMeDesc.WordWrap := True;
  LblJustForMeDesc.Width := ScaleX(400);

  y := y + ScaleY(28);
  LblJustForMePath := TLabel.Create(InstallModePage.Surface);
  LblJustForMePath.Parent := InstallModePage.Surface;
  LblJustForMePath.Left := ScaleX(20);
  LblJustForMePath.Top := y;
  LblJustForMePath.Caption := ExpandConstant('{localappdata}\Programs\Deryxen');
  LblJustForMePath.Font.Color := $00808080;

  y := y + ScaleY(30);
  RadioAllUsers := TNewRadioButton.Create(WizardForm);
  RadioAllUsers.Parent := InstallModePage.Surface;
  RadioAllUsers.Left := ScaleX(0);
  RadioAllUsers.Top := y;
  RadioAllUsers.Width := ScaleX(420);
  RadioAllUsers.Height := ScaleY(18);
  RadioAllUsers.Caption := 'For all users';
  RadioAllUsers.Font.Style := [fsBold];

  y := y + ScaleY(20);
  LblAllUsersDesc := TLabel.Create(InstallModePage.Surface);
  LblAllUsersDesc.Parent := InstallModePage.Surface;
  LblAllUsersDesc.Left := ScaleX(20);
  LblAllUsersDesc.Top := y;
  LblAllUsersDesc.Caption := 'Requires administrator. Every account on this PC can use Deryxen. Windows will ask for permission.';
  LblAllUsersDesc.AutoSize := False;
  LblAllUsersDesc.WordWrap := True;
  LblAllUsersDesc.Width := ScaleX(400);

  y := y + ScaleY(28);
  LblAllUsersPath := TLabel.Create(InstallModePage.Surface);
  LblAllUsersPath.Parent := InstallModePage.Surface;
  LblAllUsersPath.Left := ScaleX(20);
  LblAllUsersPath.Top := y;
  LblAllUsersPath.Caption := ExpandConstant('{pf}\Deryxen');
  LblAllUsersPath.Font.Color := $00808080;
end;
