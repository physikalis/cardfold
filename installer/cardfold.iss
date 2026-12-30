; Cardfold – Installer für Windows (Inno Setup 6, https://jrsoftware.org/isinfo.php).
; Bauen:  pwsh installer\bauen.ps1   (oder nach dem Release-Bau: ISCC.exe installer\cardfold.iss)
; Update durch Cardfold selbst (src/update.rs): /SILENT /SUPPRESSMSGBOXES [/NEUSTART=1]; Cardfold sucht neue Setups in dem
; Ordner, aus dem dieses hier gestartet wurde. Dafür gehört neben jedes Setup die Unterschrift (examples/setup_signieren.rs).
; Unbeaufsichtigt: /VERYSILENT /CURRENTUSER|/ALLUSERS /DATEN=profil|ordner|portabel /DIR="..."

#ifndef Quelle
  #define Quelle AddBackslash(SourcePath) + "..\target\release"
#endif
#define Exe "Cardfold.exe"
; So hieß das Programm bis Build 197.
#define ExeAlt "cardfold-rs.exe"
#define Bote "cardfold-browser.exe"
#define Version GetStringFileInfo(AddBackslash(Quelle) + Exe, "ProductVersion")
; Fortlaufende Build-Nummer: vierte Stelle der Dateiversion (0 = beim Bauen unbekannt).
#define VGross
#define VMittel
#define VKlein
#define Build
#expr GetVersionComponents(AddBackslash(Quelle) + Exe, VGross, VMittel, VKlein, Build)
#if Build > 0
  #define Name Version + " Build " + Str(Build)
#else
  #define Name Version
#endif

[Setup]
AppId={{5B0E6C3B-7A4E-4C0B-9E2C-3F3A1D9B8C41}
AppName=Cardfold
AppVersion={#Version}
AppVerName=Cardfold {#Name}
AppPublisher=physikalis
AppPublisherURL=https://github.com/physikalis/cardfold
DefaultDirName={autopf}\Cardfold
DisableDirPage=auto
DisableProgramGroupPage=yes
; Admin-Rechte nur, wenn sie gebraucht werden: „nur für mich“ (Vorgabe) oder „für alle“.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=Ausgabe
OutputBaseFilename=Cardfold Setup {#Name}
SetupIconFile=..\ui\cardfold.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName=Cardfold
VersionInfoVersion={#Version}.{#Build}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Der Restart Manager kann die Oberfläche nicht schließen; stattdessen fragt das Setup selbst (siehe [Code]).
CloseApplications=no
ChangesAssociations=yes
; Portabel: nur entpacken, ohne Deinstallationsprogramm und ohne Eintrag in Windows.
Uninstallable=Installiert

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Messages]
de.ConfirmUninstall=%1 samt Einstellungen entfernen?%n%nTresore (.kdbx) und Ordner „Cardfold-Sicherungen“ bleiben erhalten.
en.ConfirmUninstall=Remove %1 including its settings?%n%nVaults (.kdbx) and “Cardfold-Sicherungen” folders are kept.
es.ConfirmUninstall=¿Desea eliminar %1 junto con sus ajustes?%n%nLas bóvedas (.kdbx) y las carpetas «Cardfold-Sicherungen» se conservan.

[CustomMessages]
de.DatenTitel=Ablage der Daten
de.DatenUntertitel=Wo soll Cardfold Einstellungen und Zwischenspeicher ablegen?
de.DatenHinweis=Deine Tresore bleiben immer dort, wo du sie speicherst. Im Benutzerprofil hat jeder Windows-Benutzer eigene Einstellungen. Der Ordner „Daten“ neben dem Programm hält alles beisammen. Portabel heißt: nur entpacken, ohne Startmenü, Registry und Deinstallation.
de.DatenProfil=Im Benutzerprofil (%APPDATA%\Cardfold) – empfohlen
de.DatenOrdner=AppData nicht verwenden: Ordner „Daten“ neben dem Programm
de.DatenPortabel=Portabel (z. B. für einen USB-Stick)
de.PortabelOrdner=Cardfold portabel
de.NurAdminTitel=Dieser Ordner braucht Admin-Rechte
de.NurAdminText=In „%1“ darf nur mit Admin-Rechten geschrieben werden.%n%nMit Admin-Rechten startet das Setup neu und installiert für alle Benutzer.
de.MitAdmin=Mit Admin-Rechten installieren
de.AndererOrdner=Anderen Ordner wählen
de.NurAdminPortabel=In diesem Ordner darf nur mit Admin-Rechten geschrieben werden. Eine portable Version könnte dort nichts speichern – bitte wähle einen anderen Ordner.
de.OrdnerHatDaten=In diesem Ordner liegt Cardfold mit eigenem Datenordner (cardfold.ini). Er wird weiter verwendet.
de.OrdnerHatInstallation=In diesem Ordner ist ein Programm installiert (mit Deinstallation). Für die portable Version wähle bitte einen anderen Ordner.
de.BitteSchliessen=Cardfold läuft noch. Bitte schließe es und klicke dann auf „Wiederholen“.
de.NochOffen=Cardfold läuft noch. Bitte schließe es und starte das Setup dann erneut.
de.FirewallMitAdmin=Firewall: Freigabe für Cardfold.exe und die Abgleich-Ports 47820/47821, nur für private Netzwerke und nur für Geräte im eigenen Netz (Abgleich mit dem Handy).
de.FirewallOhneAdmin=Firewall: Es wird keine Regel angelegt. Windows fragt beim ersten Abgleich mit dem Handy selbst (bitte nur private Netzwerke zulassen). Diese Regel kann ohne Admin-Rechte nicht wieder entfernt werden.
de.GemeinsamHinweis=Hinweis: Der Ordner „Daten“ gilt für alle Benutzer dieses PCs gemeinsam.
de.TresorTyp=KeePass-Tresor

en.DatenTitel=Data location
en.DatenUntertitel=Where should Cardfold keep its settings and cache?
en.DatenHinweis=Your vaults always stay where you save them. In the user profile every Windows user has their own settings. The “Daten” folder next to the program keeps everything together. Portable means: extract only, no Start menu, registry or uninstaller.
en.DatenProfil=In the user profile (%APPDATA%\Cardfold) – recommended
en.DatenOrdner=Do not use AppData: “Daten” folder next to the program
en.DatenPortabel=Portable (for example on a USB stick)
en.PortabelOrdner=Cardfold portable
en.NurAdminTitel=This folder requires administrator rights
en.NurAdminText=Writing to “%1” requires administrator rights.%n%nWith administrator rights Setup restarts and installs for all users.
en.MitAdmin=Install with administrator rights
en.AndererOrdner=Choose another folder
en.NurAdminPortabel=Writing to this folder requires administrator rights. A portable version could not save anything there – please choose another folder.
en.OrdnerHatDaten=This folder contains Cardfold with its own data folder (cardfold.ini). It will continue to be used.
en.OrdnerHatInstallation=A program is installed in this folder (with uninstaller). Please choose another folder for the portable version.
en.BitteSchliessen=Cardfold is still running. Please close it and click “Retry”.
en.NochOffen=Cardfold is still running. Please close it and then run Setup again.
en.FirewallMitAdmin=Firewall: rule for Cardfold.exe and the sync ports 47820/47821, private networks only and devices on your own network only (sync with your phone).
en.FirewallOhneAdmin=Firewall: no rule is added. Windows will ask at the first sync with your phone (please allow private networks only). That rule cannot be removed without administrator rights.
en.GemeinsamHinweis=Note: the “Daten” folder is shared by all users of this PC.
en.TresorTyp=KeePass vault

es.DatenTitel=Ubicación de los datos
es.DatenUntertitel=¿Dónde debe guardar Cardfold los ajustes y la caché?
es.DatenHinweis=Sus bóvedas permanecen siempre donde las guarde. En el perfil de usuario, cada usuario de Windows tiene sus propios ajustes. La carpeta «Daten» junto al programa lo mantiene todo reunido. Portátil significa: solo extraer, sin menú Inicio, registro ni desinstalación.
es.DatenProfil=En el perfil de usuario (%APPDATA%\Cardfold), recomendado
es.DatenOrdner=No usar AppData: carpeta «Daten» junto al programa
es.DatenPortabel=Portátil (por ejemplo, en una memoria USB)
es.PortabelOrdner=Cardfold portátil
es.NurAdminTitel=Esta carpeta requiere permisos de administrador
es.NurAdminText=Para escribir en «%1» se necesitan permisos de administrador.%n%nCon permisos de administrador, el instalador se reinicia e instala para todos los usuarios.
es.MitAdmin=Instalar como administrador
es.AndererOrdner=Elegir otra carpeta
es.NurAdminPortabel=Para escribir en esta carpeta se necesitan permisos de administrador. Una versión portátil no podría guardar nada allí; elija otra carpeta.
es.OrdnerHatDaten=Esta carpeta contiene Cardfold con su propia carpeta de datos (cardfold.ini). Se seguirá utilizando.
es.OrdnerHatInstallation=En esta carpeta hay un programa instalado (con desinstalación). Elija otra carpeta para la versión portátil.
es.BitteSchliessen=Cardfold sigue en ejecución. Ciérrelo y pulse «Reintentar».
es.NochOffen=Cardfold sigue en ejecución. Ciérrelo y vuelva a ejecutar el instalador.
es.FirewallMitAdmin=Cortafuegos: regla para Cardfold.exe y los puertos de sincronización 47820/47821, solo redes privadas y solo dispositivos de la propia red (sincronización con el móvil).
es.FirewallOhneAdmin=Cortafuegos: no se crea ninguna regla. Windows preguntará en la primera sincronización con el móvil (permita solo redes privadas). Esa regla no puede eliminarse sin permisos de administrador.
es.GemeinsamHinweis=Nota: la carpeta «Daten» es común a todos los usuarios de este PC.
es.TresorTyp=Bóveda KeePass

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked; Check: Installiert
Name: "autostart"; Description: "{cm:AutoStartProgram,Cardfold}"; Flags: unchecked; Check: Installiert

[InstallDelete]
Type: files; Name: "{app}\{#ExeAlt}"

[Files]
Source: "{#Quelle}\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Quelle}\{#Bote}"; DestDir: "{app}"; Flags: ignoreversion

[Dirs]
Name: "{app}\Daten"; Check: DatenNurEigene
Name: "{app}\Daten"; Permissions: users-modify; Check: DatenGemeinsam

[INI]
; Schaltet das Programm auf den Ordner „Daten“ neben der exe um.
Filename: "{app}\cardfold.ini"; Section: "Cardfold"; Key: "Daten"; String: "Daten"; Check: DatenImOrdner

[Icons]
Name: "{autoprograms}\Cardfold"; Filename: "{app}\{#Exe}"; Check: Installiert
Name: "{autodesktop}\Cardfold"; Filename: "{app}\{#Exe}"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Cardfold"; ValueData: """{app}\{#Exe}"""; Flags: uninsdeletevalue; Tasks: autostart
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Cardfold"; Flags: deletevalue; Tasks: not autostart; Check: Installiert
; .kdbx nur unter „Öffnen mit“ anbieten, die Vorgabe (z. B. KeePassXC) bleibt.
Root: HKA; Subkey: "Software\Classes\.kdbx"; Flags: uninsdeletekeyifempty; Check: Installiert
Root: HKA; Subkey: "Software\Classes\.kdbx\OpenWithProgids"; ValueType: string; ValueName: "Cardfold.kdbx"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Cardfold.kdbx"; ValueType: string; ValueData: "{cm:TresorTyp}"; Flags: uninsdeletekey; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Cardfold.kdbx\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Exe},0"; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Cardfold.kdbx\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Cardfold"; Flags: uninsdeletekey; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}\SupportedTypes"; ValueType: string; ValueName: ".kdbx"; ValueData: ""; Check: Installiert
Root: HKA; Subkey: "Software\Classes\Applications\{#Exe}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Exe}"" ""%1"""; Check: Installiert

Root: HKA; Subkey: "Software\Classes\Applications\{#ExeAlt}"; ValueType: none; Flags: deletekey; Check: Installiert

[Run]
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=all program=""{app}\{#ExeAlt}"""; Flags: runhidden; Check: MitFirewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=all program=""{app}\{#Exe}"""; Flags: runhidden; Check: MitFirewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""Cardfold"" dir=in action=allow program=""{app}\{#Exe}"" profile=private enable=yes"; Flags: runhidden; Check: MitFirewall
; Zusätzlich nach Port: Liegt {app} hinter einer Junction oder einem subst-Laufwerk, passt die Programmregel nie,
; weil die Firewall den echten Speicherort vergleicht. Nur private Netze, nur das eigene Teilnetz.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Cardfold Abgleich"""; Flags: runhidden; Check: MitFirewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""Cardfold Abgleich"" dir=in action=allow protocol=TCP localport=47821 remoteip=localsubnet profile=private enable=yes"; Flags: runhidden; Check: MitFirewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""Cardfold Abgleich"" dir=in action=allow protocol=UDP localport=47820 remoteip=localsubnet profile=private enable=yes"; Flags: runhidden; Check: MitFirewall
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,Cardfold}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#Exe}"; Flags: nowait runasoriginaluser; Check: NachUpdateOeffnen

[UninstallRun]
; Läuft vor dem Löschen der Dateien: Browser-Anschluss zurück, Hello-Schlüssel, Einstellungen, Zwischenspeicher.
Filename: "{app}\{#Exe}"; Parameters: "--aufraeumen"; Flags: runhidden waituntilterminated; RunOnceId: "aufraeumen"
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=all program=""{app}\{#Exe}"""; Flags: runhidden; RunOnceId: "firewall"; Check: MitFirewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Cardfold Abgleich"""; Flags: runhidden; RunOnceId: "firewall-ports"; Check: MitFirewall

[UninstallDelete]
Type: files; Name: "{app}\cardfold.ini"
Type: files; Name: "{app}\update-ordner.txt"
Type: files; Name: "{app}\cardfold-browser.alt*"
Type: dirifempty; Name: "{app}\Daten"
Type: dirifempty; Name: "{app}"

[Code]
const
  Profil = 0;
  Ordner = 1;
  Portabel = 2;

var
  DatenSeite: TInputOptionWizardPage;
  Frueher, Vorschlag: String;
  NeuStart, Beendet, Fertig: Boolean;

function Modus: Integer;
begin
  if DatenSeite = nil then Result := Profil else Result := DatenSeite.SelectedValueIndex;
end;

function ModusName: String;
begin
  case Modus of
    Ordner: Result := 'ordner';
    Portabel: Result := 'portabel';
  else
    Result := 'profil';
  end;
end;

function Installiert: Boolean;
begin
  Result := Modus <> Portabel;
end;

function DatenImOrdner: Boolean;
begin
  Result := Modus <> Profil;
end;

function DatenNurEigene: Boolean;
begin
  Result := DatenImOrdner and not IsAdminInstallMode;
end;

function DatenGemeinsam: Boolean;
begin
  Result := DatenImOrdner and IsAdminInstallMode;
end;

function MitFirewall: Boolean;
begin
  Result := IsAdminInstallMode and Installiert;
end;

{ Von Cardfold selbst gestartetes Update: danach wieder öffnen. }
function NachUpdateOeffnen: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:NEUSTART|0}') = '1');
end;

procedure InitializeWizard;
var
  Wahl: String;
begin
  DatenSeite := CreateInputOptionPage(wpWelcome, CustomMessage('DatenTitel'), CustomMessage('DatenUntertitel'),
    CustomMessage('DatenHinweis'), True, False);
  DatenSeite.Add(CustomMessage('DatenProfil'));
  DatenSeite.Add(CustomMessage('DatenOrdner'));
  DatenSeite.Add(CustomMessage('DatenPortabel'));
  { Beim Drüberinstallieren bleibt die bisherige Ablage, sonst lägen die Einstellungen am falschen Ort. }
  Frueher := GetPreviousData('Daten', '');
  if Frueher <> '' then Wahl := Frueher else Wahl := Lowercase(ExpandConstant('{param:DATEN|profil}'));
  if Wahl = 'ordner' then DatenSeite.SelectedValueIndex := Ordner
  else if Wahl = 'portabel' then DatenSeite.SelectedValueIndex := Portabel
  else DatenSeite.SelectedValueIndex := Profil;
  Vorschlag := '';
  WizardForm.ReadyMemo.ScrollBars := ssVertical;
  WizardForm.ReadyMemo.WordWrap := True;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  SetPreviousData(PreviousDataKey, 'Daten', ModusName);
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (DatenSeite <> nil) and (PageID = DatenSeite.ID) and (Frueher <> '');
end;

procedure CurPageChanged(CurPageID: Integer);
var
  Stick: String;
begin
  if CurPageID <> wpSelectDir then exit;
  { Portabel gehört nicht in den Programme-Ordner: eigenen Vorschlag machen. }
  Stick := AddBackslash(ExpandConstant('{userdesktop}')) + CustomMessage('PortabelOrdner');
  if (Modus = Portabel) and (CompareText(WizardForm.DirEdit.Text, ExpandConstant('{autopf}\Cardfold')) = 0)
    and (ExpandConstant('{param:DIR|}') = '') then
  begin
    Vorschlag := WizardForm.DirEdit.Text;
    WizardForm.DirEdit.Text := Stick;
  end
  else if (Modus <> Portabel) and (Vorschlag <> '') and (CompareText(WizardForm.DirEdit.Text, Stick) = 0) then
    WizardForm.DirEdit.Text := Vorschlag;
end;

{ Legt den Ordner probeweise an, schreibt eine Datei und räumt beides wieder weg. }
function Beschreibbar(Dir: String): Boolean;
var
  Fehlend: array of String;
  N, I: Integer;
  D, Probe: String;
begin
  D := RemoveBackslashUnlessRoot(Dir);
  N := 0;
  while (D <> '') and not DirExists(D) and (ExtractFileDir(D) <> D) do
  begin
    SetArrayLength(Fehlend, N + 1);
    Fehlend[N] := D;
    N := N + 1;
    D := ExtractFileDir(D);
  end;
  Result := ForceDirectories(Dir);
  if Result then
  begin
    Probe := AddBackslash(Dir) + 'cardfold-schreibprobe.tmp';
    Result := SaveStringToFile(Probe, '', False);
    if Result then DeleteFile(Probe);
  end;
  for I := 0 to N - 1 do RemoveDir(Fehlend[I]);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Dir, Args: String;
  Fehler: Integer;
begin
  Result := True;
  if CurPageID <> wpSelectDir then exit;
  Dir := WizardDirValue;
  if (Modus = Portabel) and FileExists(AddBackslash(Dir) + 'unins000.exe') then
  begin
    SuppressibleMsgBox(CustomMessage('OrdnerHatInstallation'), mbError, MB_OK, IDOK);
    Result := False;
    exit;
  end;
  if (Modus = Profil) and FileExists(AddBackslash(Dir) + 'cardfold.ini') then
  begin
    SuppressibleMsgBox(CustomMessage('OrdnerHatDaten'), mbInformation, MB_OK, IDOK);
    DatenSeite.SelectedValueIndex := Ordner;
  end;
  if IsAdmin or Beschreibbar(Dir) then exit;

  Result := False;
  if Modus = Portabel then
  begin
    SuppressibleMsgBox(CustomMessage('NurAdminPortabel'), mbError, MB_OK, IDOK);
    exit;
  end;
  if SuppressibleTaskDialogMsgBox(CustomMessage('NurAdminTitel'), FmtMessage(CustomMessage('NurAdminText'), [Dir]),
    mbConfirmation, MB_YESNO, [CustomMessage('MitAdmin'), CustomMessage('AndererOrdner')], 0, IDNO) <> IDYES then exit;
  Args := '/ALLUSERS /LANG=' + ActiveLanguage + ' /DATEN=' + ModusName + ' /DIR="' + RemoveBackslashUnlessRoot(Dir) + '"';
  if ShellExec('runas', ExpandConstant('{srcexe}'), Args, '', SW_SHOWNORMAL, ewNoWait, Fehler) then
  begin
    NeuStart := True;
    WizardForm.Close;
  end;
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  if NeuStart then Confirm := False;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo,
  MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine + CustomMessage('DatenTitel') + NewLine + Space;
  case Modus of
    Ordner: Result := Result + CustomMessage('DatenOrdner');
    Portabel: Result := Result + CustomMessage('DatenPortabel');
  else
    Result := Result + CustomMessage('DatenProfil');
  end;
  if MemoTasksInfo <> '' then Result := Result + NewLine + NewLine + MemoTasksInfo;
  Result := Result + NewLine + NewLine;
  if MitFirewall then Result := Result + CustomMessage('FirewallMitAdmin')
  else Result := Result + CustomMessage('FirewallOhneAdmin');
  if DatenGemeinsam then Result := Result + NewLine + NewLine + CustomMessage('GemeinsamHinweis');
end;

{ Der Browser-Bote läuft, solange ein Browser offen ist, und hat kein Fenster zum Schließen.
  Er speichert nichts; beendet wird nur der aus genau diesem Programmordner. }
procedure BoteBeenden;
var
  Pfad: String;
  Code: Integer;
begin
  Pfad := ExpandConstant('{app}\{#Bote}');
  if not FileExists(Pfad) then exit;
  StringChangeEx(Pfad, '''', '''''', True);
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "Get-Process | Where-Object { $_.Path -eq ''' + Pfad + ''' -or $_.Path -like ''' + ChangeFileExt(Pfad, '.alt*') + ''' } | Stop-Process -Force; Start-Sleep -Milliseconds 300"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

{ Eine laufende exe lässt sich nicht zum Schreiben öffnen. }
function Gesperrt(Datei: String): Boolean;
var
  S: TFileStream;
begin
  Result := False;
  if not FileExists(Datei) then exit;
  try
    S := TFileStream.Create(Datei, fmOpenReadWrite or fmShareDenyNone);
    S.Free;
  except
    Result := True;
  end;
end;

{ Ein laufender Bote wird bei einem Update nur umbenannt: So bleibt der Browser verbunden, und erst der nächste
  Start des Browsers nimmt den neuen. Cardfold löscht den alten, sobald er nicht mehr läuft. }
procedure BoteBeiseite;
var
  Pfad, Alt: String;
  I: Integer;
begin
  Pfad := ExpandConstant('{app}\{#Bote}');
  for I := 1 to 20 do DeleteFile(ChangeFileExt(Pfad, '.alt' + IntToStr(I)));
  if not Gesperrt(Pfad) then exit;
  for I := 1 to 20 do
  begin
    Alt := ChangeFileExt(Pfad, '.alt' + IntToStr(I));
    if not FileExists(Alt) then
      if RenameFile(Pfad, Alt) then exit;
  end;
  BoteBeenden;
end;

function CardfoldLaeuft: Boolean;
begin
  Result := Gesperrt(ExpandConstant('{app}\{#Exe}')) or Gesperrt(ExpandConstant('{app}\{#ExeAlt}'));
end;

{ Fragt, bis das Cardfold aus diesem Programmordner geschlossen ist; andere Fassungen dürfen weiterlaufen. }
function CardfoldGeschlossen: Boolean;
var
  I: Integer;
begin
  Result := True;
  if not IsUninstaller then
    if WizardSilent then
    begin
      { Cardfold wartet auf dieses Zeichen und beendet sich dann selbst (src/update.rs). }
      CreateMutex('CardfoldUpdateBereit');
      for I := 1 to 360 do
        if CardfoldLaeuft then Sleep(250) else break;
    end;
  while Result and CardfoldLaeuft do
    Result := SuppressibleMsgBox(CustomMessage('BitteSchliessen'), mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  Beendet := CardfoldGeschlossen;
  if Beendet then BoteBeiseite else Result := CustomMessage('NochOffen');
end;

{ Verknüpfungen des Benutzers (Taskleiste, Startmenü, Desktop) auf den früheren Programmnamen umstellen. }
procedure VerknuepfungenUmstellen(Ordner: String);
var
  F: TFindRec;
  Shell, Lnk: Variant;
begin
  if not FindFirst(AddBackslash(Ordner) + '*.lnk', F) then exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    repeat
      Lnk := Shell.CreateShortcut(AddBackslash(Ordner) + F.Name);
      if CompareText(Lnk.TargetPath, ExpandConstant('{app}\{#ExeAlt}')) = 0 then
      begin
        Lnk.TargetPath := ExpandConstant('{app}\{#Exe}');
        Lnk.Save;
      end;
    until not FindNext(F);
  except
    Log('Verknüpfungen in ' + Ordner + ' nicht umgestellt: ' + GetExceptionMessage);
  end;
  FindClose(F);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Zeile: TArrayOfString;
  Angeheftet: String;
begin
  if CurStep = ssDone then Fertig := True;
  if CurStep <> ssPostInstall then exit;
  { Hier sucht Cardfold künftig nach neuen Setups. }
  SetArrayLength(Zeile, 1);
  Zeile[0] := RemoveBackslashUnlessRoot(ExpandConstant('{src}'));
  SaveStringsToUTF8File(ExpandConstant('{app}\update-ordner.txt'), Zeile, False);
  if not Installiert then exit;
  Angeheftet := ExpandConstant('{userappdata}\Microsoft\Internet Explorer\Quick Launch\User Pinned\');
  VerknuepfungenUmstellen(Angeheftet + 'TaskBar');
  VerknuepfungenUmstellen(Angeheftet + 'StartMenu');
  VerknuepfungenUmstellen(ExpandConstant('{userdesktop}'));
  VerknuepfungenUmstellen(ExpandConstant('{userstartup}'));
end;

{ Scheitert ein Update, nachdem Cardfold sich beendet hat, das bisherige wieder öffnen. }
procedure DeinitializeSetup;
var
  Code: Integer;
  Datei: String;
begin
  if not Beendet or Fertig then exit;
  if not NachUpdateOeffnen then exit;
  Datei := ExpandConstant('{app}\{#Exe}');
  if FileExists(Datei) then ExecAsOriginalUser(Datei, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function InitializeUninstall: Boolean;
begin
  Result := CardfoldGeschlossen;
  if Result then BoteBeenden;
end;

{ Werte, die Windows selbst zu unseren Programmdateien anlegt. }
procedure WerteZumProgrammLoeschen(Schluessel: String);
var
  Namen: TArrayOfString;
  I: Integer;
  App: String;
begin
  App := Lowercase(ExpandConstant('{app}\'));
  if RegGetValueNames(HKCU, Schluessel, Namen) then
    for I := 0 to GetArrayLength(Namen) - 1 do
      if Pos(App, Lowercase(Namen[I])) = 1 then RegDeleteValue(HKCU, Schluessel, Namen[I]);
end;

{ Windows merkt sich zu jeder neuen Verknüpfung Pfad und Ziel; die Einträge zu Cardfold entfernen. }
procedure VerknuepfungsVerlaufLoeschen;
var
  Namen: TArrayOfString;
  I: Integer;
  Schluessel, Wert, App: String;
begin
  Schluessel := 'Software\Microsoft\Windows\CurrentVersion\UFH\SHC';
  App := Lowercase(ExpandConstant('{app}\'));
  if RegGetValueNames(HKCU, Schluessel, Namen) then
    for I := 0 to GetArrayLength(Namen) - 1 do
      if RegQueryMultiStringValue(HKCU, Schluessel, Namen[I], Wert) and (Pos(App, Lowercase(Wert)) > 0) then
        RegDeleteValue(HKCU, Schluessel, Namen[I]);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Toasts: String;
begin
  if CurUninstallStep <> usPostUninstall then exit;
  VerknuepfungsVerlaufLoeschen;
  WerteZumProgrammLoeschen('Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache');
  WerteZumProgrammLoeschen('Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store');
  WerteZumProgrammLoeschen('Software\Microsoft\Windows\CurrentVersion\Explorer\FeatureUsage\AppLaunch');
  WerteZumProgrammLoeschen('Software\Microsoft\Windows\CurrentVersion\Explorer\FeatureUsage\AppSwitched');
  WerteZumProgrammLoeschen('Software\Microsoft\Windows\CurrentVersion\Explorer\FeatureUsage\ShowJumpView');
  WerteZumProgrammLoeschen('Software\Microsoft\Windows\CurrentVersion\Search\JumplistData');
  Toasts := 'Software\Microsoft\Windows\CurrentVersion\ApplicationAssociationToasts';
  RegDeleteValue(HKCU, Toasts, 'Cardfold.kdbx_.kdbx');
  RegDeleteValue(HKCU, Toasts, 'Applications\{#Exe}_.kdbx');
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.kdbx\OpenWithProgids', 'Cardfold.kdbx');
end;
