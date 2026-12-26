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

[Messages]
WelcomeLabel1=Welcome to Deryxen
WelcomeLabel2=Crafted for Seamless Efficiency.\n\nA native Windows utility built in Rust for system monitoring, maintenance, and screen time.

[Code]
var
  InstallModePage: TWizardPage;
  RadioJustForMe: TRadioButton;
  RadioAllUsers: TRadioButton;
  LblRecommended: TLabel;
  LblJustForMeDesc: TLabel;
  LblJustForMePath: TLabel;
  LblAllUsersDesc: TLabel;
  LblAllUsersPath: TLabel;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    // Nothing to delete. Data is preserved on purpose.
  end;
end;

function InitializeSetup(): Boolean;
begin
  Result := True;
end;

procedure InitializeWizard();
var
  y: Integer;
begin
  InstallModePage := CreateCustomPage(wpWelcome,
    'Choose how to install',
    'You can change this later by reinstalling.');

  y := ScaleY(4);

  RadioJustForMe := CreateRadioButton(InstallModePage.Surface,
    'Just for me', True, ScaleX(0), y, ScaleX(400), ScaleY(18), nil);
  RadioJustForMe.Font.Style := [fsBold];
  if not IsAdminInstallMode then
    RadioJustForMe.Checked := True;

  LblRecommended := TLabel.Create(InstallModePage.Surface);
  LblRecommended.Parent := InstallModePage.Surface;
  LblRecommended.Left := ScaleX(150);
  LblRecommended.Top := y + ScaleY(2);
  LblRecommended.Caption := 'Recommended';
  LblRecommended.Font.Color := $00A0A0A0;
  LblRecommended.Font.Style := [fsItalic];

  y := y + ScaleY(22);
  LblJustForMeDesc := TLabel.Create(InstallModePage.Surface);
  LblJustForMeDesc.Parent := InstallModePage.Surface;
  LblJustForMeDesc.Left := ScaleX(20);
  LblJustForMeDesc.Top := y;
  LblJustForMeDesc.Caption := 'No administrator permission needed. Only your account can use Deryxen.';
  LblJustForMeDesc.AutoSize := False;
  LblJustForMeDesc.WordWrap := True;
  LblJustForMeDesc.Width := ScaleX(380);

  y := y + ScaleY(30);
  LblJustForMePath := TLabel.Create(InstallModePage.Surface);
  LblJustForMePath.Parent := InstallModePage.Surface;
  LblJustForMePath.Left := ScaleX(20);
  LblJustForMePath.Top := y;
  LblJustForMePath.Caption := '%LocalAppData%\Programs\Deryxen';
  LblJustForMePath.Font.Color := $00808080;

  y := y + ScaleY(34);
  RadioAllUsers := CreateRadioButton(InstallModePage.Surface,
    'For all users', False, ScaleX(0), y, ScaleX(400), ScaleY(18), nil);
  RadioAllUsers.Font.Style := [fsBold];
  if IsAdminInstallMode then
    RadioAllUsers.Checked := True;

  y := y + ScaleY(22);
  LblAllUsersDesc := TLabel.Create(InstallModePage.Surface);
  LblAllUsersDesc.Parent := InstallModePage.Surface;
  LblAllUsersDesc.Left := ScaleX(20);
  LblAllUsersDesc.Top := y;
  LblAllUsersDesc.Caption := 'Requires administrator. Every account on this PC can use Deryxen. Windows will ask for permission.';
  LblAllUsersDesc.AutoSize := False;
  LblAllUsersDesc.WordWrap := True;
  LblAllUsersDesc.Width := ScaleX(380);

  y := y + ScaleY(30);
  LblAllUsersPath := TLabel.Create(InstallModePage.Surface);
  LblAllUsersPath.Parent := InstallModePage.Surface;
  LblAllUsersPath.Left := ScaleX(20);
  LblAllUsersPath.Top := y;
  LblAllUsersPath.Caption := 'C:\Program Files\Deryxen';
  LblAllUsersPath.Font.Color := $00808080;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = InstallModePage.ID then
  begin
    if RadioAllUsers.Checked and not IsAdminInstallMode then
    begin
      MsgBox('To install for all users, please restart this installer as an administrator.', mbInformation, MB_OK);
      Result := False;
    end;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  // Intentionally empty; hook for future per-page tweaks.
end;
