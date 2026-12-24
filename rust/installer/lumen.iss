; Instalátor nativního Lumenu. Instaluje jen pro přihlášeného uživatele, práva správce nepotřebuje.
; Jméno, složka i zástupci se liší od starší webové verze, takže obě mohou být v počítači najednou.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6E0B4C0B-5F0D-4C53-9C1E-6B0C6B0E7A51}
AppName=Lumen Player
AppVersion={#AppVersion}
AppVerName=Lumen Player {#AppVersion}
AppPublisher=Lumen
DefaultDirName={autopf}\Lumen Player
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
DisableWelcomePage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\LICENSE.txt
OutputDir=..\dist\setup
OutputBaseFilename=Lumen-Setup
SetupIconFile=..\..\shell\res\lumen.ico
UninstallDisplayIcon={app}\Lumen.exe
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes

[Languages]
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
cs.DeleteData=Smazat i nastavení, knihovnu a uložené doplňky?
en.DeleteData=Also delete settings, library and saved addons?

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\dist\Lumen\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lumen Player"; Filename: "{app}\Lumen.exe"
Name: "{autodesktop}\Lumen Player"; Filename: "{app}\Lumen.exe"; Tasks: desktop

[Run]
Filename: "{app}\Lumen.exe"; Description: "{cm:LaunchProgram,Lumen Player}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  { Data se smažou jen na výslovné přání, tichá odinstalace je nechá. }
  if (Step = usPostUninstall) and not UninstallSilent then
    if MsgBox(CustomMessage('DeleteData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\LumenRust'), True, True, True);
end;
