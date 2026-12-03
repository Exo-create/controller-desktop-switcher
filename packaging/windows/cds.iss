; Installateur Windows de Controller Desktop Switcher (Inno Setup 6).
; Installation par utilisateur, sans droits administrateur, dans %LOCALAPPDATA%\Programs.
; Construit par la CI : iscc /DAppVersion=x.y.z packaging\windows\cds.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6C1F0D3E-5B2A-4E8F-9C7D-2A4B6E8F0C1D}
AppName=Controller Desktop Switcher
AppVersion={#AppVersion}
AppPublisher=Controller Desktop Switcher contributors
AppPublisherURL=https://github.com/Exo-create/controller-desktop-switcher
DefaultDirName={localappdata}\Programs\Controller Desktop Switcher
DefaultGroupName=Controller Desktop Switcher
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\..\target\installer
OutputBaseFilename=controller-desktop-switcher-{#AppVersion}-windows-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\..\LICENSE
UninstallDisplayName=Controller Desktop Switcher
UninstallDisplayIcon={app}\cds.exe
CloseApplications=no

[Tasks]
Name: "startservice"; Description: "Start the service now and every time Windows starts"; Flags: checkedonce

[Files]
Source: "..\..\target\release\cds.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\cds-daemon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\cds-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\cds-probe.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\docs\USER_GUIDE.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\..\INSTALL.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Controller Desktop Switcher"; Filename: "{app}\cds.exe"; WorkingDir: "{app}"; Comment: "Settings and status"

[Run]
Filename: "{app}\cds-daemon.exe"; Parameters: "start"; Flags: runhidden; Tasks: startservice; StatusMsg: "Starting the service..."
Filename: "{app}\cds.exe"; Description: "Open Controller Desktop Switcher"; Flags: postinstall nowait skipifsilent

[UninstallRun]
; Arrêt propre et retrait de l'entrée « démarrer avec Windows » (créée par le programme, pas par l'installateur).
Filename: "{app}\cds-daemon.exe"; Parameters: "stop"; Flags: runhidden; RunOnceId: "StopService"

[Code]
// Mise à jour : le service tourne et verrouille ses fichiers ; on l'arrête avant de copier.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
  Daemon: String;
begin
  Daemon := ExpandConstant('{app}\cds-daemon.exe');
  if FileExists(Daemon) then
    Exec(Daemon, 'stop', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;

// Désinstallation : proposer de supprimer aussi les réglages et le journal.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    if (not UninstallSilent()) and (MsgBox('Also delete your settings and log files?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
    begin
      DelTree(ExpandConstant('{userappdata}\controller-desktop-switcher'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\controller-desktop-switcher'), True, True, True);
    end;
end;
