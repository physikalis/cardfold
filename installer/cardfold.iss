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
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"

[Messages]
de.ConfirmUninstall=%1 samt Einstellungen entfernen?%n%nTresore (.kdbx) und Ordner „Cardfold-Sicherungen“ bleiben erhalten.
en.ConfirmUninstall=Remove %1 including its settings?%n%nVaults (.kdbx) and “Cardfold-Sicherungen” folders are kept.
es.ConfirmUninstall=¿Quieres eliminar %1 junto con sus ajustes?%n%nLas bóvedas (.kdbx) y las carpetas «Cardfold-Sicherungen» se conservan.
fr.ConfirmUninstall=Supprimer %1 et ses paramètres ?%n%nLes coffres (.kdbx) et les dossiers « Cardfold-Sicherungen » sont conservés.
it.ConfirmUninstall=Rimuovere %1 e le sue impostazioni?%n%nLe casseforti (.kdbx) e le cartelle «Cardfold-Sicherungen» vengono mantenute.
pt.ConfirmUninstall=Remover o %1 junto com as configurações?%n%nOs cofres (.kdbx) e as pastas “Cardfold-Sicherungen” são mantidos.
nl.ConfirmUninstall=%1 met alle instellingen verwijderen?%n%nKluizen (.kdbx) en mappen “Cardfold-Sicherungen” blijven behouden.
pl.ConfirmUninstall=Usunąć %1 wraz z ustawieniami?%n%nSejfy (.kdbx) i foldery „Cardfold-Sicherungen” zostaną zachowane.
ja.ConfirmUninstall=%1 と設定を削除しますか？%n%n保管庫（.kdbx）と「Cardfold-Sicherungen」フォルダーは残ります。
ko.ConfirmUninstall=%1 및 설정을 제거하시겠습니까?%n%n보관함(.kdbx)과 “Cardfold-Sicherungen” 폴더는 유지됩니다.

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
de.BitteSchliessen=Cardfold läuft noch, vielleicht nur als Symbol neben der Uhr. Bitte beende es und klicke dann auf „Wiederholen“.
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
en.BitteSchliessen=Cardfold is still running, perhaps only as an icon next to the clock. Please quit it and click “Retry”.
en.NochOffen=Cardfold is still running. Please close it and then run Setup again.
en.FirewallMitAdmin=Firewall: rule for Cardfold.exe and the sync ports 47820/47821, private networks only and devices on your own network only (sync with your phone).
en.FirewallOhneAdmin=Firewall: no rule is added. Windows will ask at the first sync with your phone (please allow private networks only). That rule cannot be removed without administrator rights.
en.GemeinsamHinweis=Note: the “Daten” folder is shared by all users of this PC.
en.TresorTyp=KeePass vault

es.DatenTitel=Ubicación de los datos
es.DatenUntertitel=¿Dónde debe guardar Cardfold los ajustes y la caché?
es.DatenHinweis=Tus bóvedas permanecen siempre donde las guardes. En el perfil de usuario, cada usuario de Windows tiene sus propios ajustes. La carpeta «Daten» junto al programa lo mantiene todo reunido. Portátil significa: solo extraer, sin menú Inicio, registro ni desinstalación.
es.DatenProfil=En el perfil de usuario (%APPDATA%\Cardfold), recomendado
es.DatenOrdner=No usar AppData: carpeta «Daten» junto al programa
es.DatenPortabel=Portátil (por ejemplo, en una memoria USB)
es.PortabelOrdner=Cardfold portátil
es.NurAdminTitel=Esta carpeta requiere permisos de administrador
es.NurAdminText=Para escribir en «%1» se necesitan permisos de administrador.%n%nCon permisos de administrador, el instalador se reinicia e instala para todos los usuarios.
es.MitAdmin=Instalar como administrador
es.AndererOrdner=Elegir otra carpeta
es.NurAdminPortabel=Para escribir en esta carpeta se necesitan permisos de administrador. Una versión portátil no podría guardar nada allí; elige otra carpeta.
es.OrdnerHatDaten=Esta carpeta contiene Cardfold con su propia carpeta de datos (cardfold.ini). Se seguirá utilizando.
es.OrdnerHatInstallation=En esta carpeta hay un programa instalado (con desinstalación). Elige otra carpeta para la versión portátil.
es.BitteSchliessen=Cardfold sigue en ejecución, quizá solo como icono junto al reloj. Ciérralo por completo y pulsa «Reintentar».
es.NochOffen=Cardfold sigue en ejecución. Ciérralo y vuelve a ejecutar el instalador.
es.FirewallMitAdmin=Cortafuegos: regla para Cardfold.exe y los puertos de sincronización 47820/47821, solo redes privadas y solo dispositivos de la propia red (sincronización con el móvil).
es.FirewallOhneAdmin=Cortafuegos: no se crea ninguna regla. Windows preguntará en la primera sincronización con el móvil (permite solo redes privadas). Esa regla no puede eliminarse sin permisos de administrador.
es.GemeinsamHinweis=Nota: la carpeta «Daten» es común a todos los usuarios de este PC.
es.TresorTyp=Bóveda KeePass

fr.DatenTitel=Emplacement des données
fr.DatenUntertitel=Où Cardfold doit-il enregistrer ses paramètres et son cache ?
fr.DatenHinweis=Vos coffres restent toujours là où vous les enregistrez. Dans le profil utilisateur, chaque utilisateur Windows a ses propres paramètres. Le dossier « Daten », à côté du programme, regroupe tout au même endroit. Portable signifie : simple extraction, sans menu Démarrer, registre ni désinstallation.
fr.DatenProfil=Dans le profil utilisateur (%APPDATA%\Cardfold) – recommandé
fr.DatenOrdner=Ne pas utiliser AppData : dossier « Daten » à côté du programme
fr.DatenPortabel=Portable (p. ex. pour une clé USB)
fr.PortabelOrdner=Cardfold portable
fr.NurAdminTitel=Ce dossier nécessite des droits d’administrateur
fr.NurAdminText=L’écriture dans « %1 » nécessite des droits d’administrateur.%n%nAvec ces droits, le programme d’installation redémarre et installe Cardfold pour tous les utilisateurs.
fr.MitAdmin=Installer en tant qu’administrateur
fr.AndererOrdner=Choisir un autre dossier
fr.NurAdminPortabel=L’écriture dans ce dossier nécessite des droits d’administrateur. Une version portable ne pourrait rien y enregistrer – veuillez choisir un autre dossier.
fr.OrdnerHatDaten=Ce dossier contient Cardfold avec son propre dossier de données (cardfold.ini). Celui-ci continuera d’être utilisé.
fr.OrdnerHatInstallation=Un programme est installé dans ce dossier (avec désinstallation). Pour la version portable, veuillez choisir un autre dossier.
fr.BitteSchliessen=Cardfold est encore ouvert, peut-être seulement sous forme d’icône près de l’horloge. Veuillez le quitter, puis réessayer.
fr.NochOffen=Cardfold est encore ouvert. Veuillez le fermer, puis relancer le programme d’installation.
fr.FirewallMitAdmin=Pare-feu : autorisation pour Cardfold.exe et les ports de synchronisation 47820/47821, uniquement pour les réseaux privés et pour les appareils de votre propre réseau (synchronisation avec le téléphone).
fr.FirewallOhneAdmin=Pare-feu : aucune règle n’est créée. Windows posera lui-même la question lors de la première synchronisation avec le téléphone (n’autorisez que les réseaux privés). Cette règle ne pourra pas être supprimée sans droits d’administrateur.
fr.GemeinsamHinweis=Remarque : le dossier « Daten » est commun à tous les utilisateurs de ce PC.
fr.TresorTyp=Coffre KeePass

it.DatenTitel=Posizione dei dati
it.DatenUntertitel=Dove deve salvare Cardfold le impostazioni e la cache?
it.DatenHinweis=Le tue casseforti restano sempre dove le salvi. Nel profilo utente ogni utente di Windows ha le proprie impostazioni. La cartella «Daten» accanto al programma tiene tutto insieme. Portatile significa: solo estrazione, senza menu Start, registro e disinstallazione.
it.DatenProfil=Nel profilo utente (%APPDATA%\Cardfold) – consigliato
it.DatenOrdner=Non usare AppData: cartella «Daten» accanto al programma
it.DatenPortabel=Portatile (ad es. per una chiavetta USB)
it.PortabelOrdner=Cardfold portatile
it.NurAdminTitel=Questa cartella richiede diritti di amministratore
it.NurAdminText=Per scrivere in «%1» servono i diritti di amministratore.%n%nCon questi diritti il programma di installazione si riavvia e installa Cardfold per tutti gli utenti.
it.MitAdmin=Installa come amministratore
it.AndererOrdner=Scegli un’altra cartella
it.NurAdminPortabel=Per scrivere in questa cartella servono i diritti di amministratore. Una versione portatile non potrebbe salvarvi nulla – scegli un’altra cartella.
it.OrdnerHatDaten=In questa cartella si trova Cardfold con una propria cartella dei dati (cardfold.ini), che continuerà a essere usata.
it.OrdnerHatInstallation=In questa cartella è installato un programma (con disinstallazione). Per la versione portatile scegli un’altra cartella.
it.BitteSchliessen=Cardfold è ancora in esecuzione, forse solo come icona accanto all’orologio. Chiudilo del tutto e poi riprova.
it.NochOffen=Cardfold è ancora in esecuzione. Chiudilo e poi avvia di nuovo il programma di installazione.
it.FirewallMitAdmin=Firewall: autorizzazione per Cardfold.exe e le porte di sincronizzazione 47820/47821, solo per reti private e solo per i dispositivi della tua rete (sincronizzazione con il telefono).
it.FirewallOhneAdmin=Firewall: non viene creata alcuna regola. Sarà Windows a chiederlo alla prima sincronizzazione con il telefono (consenti solo le reti private). Questa regola non potrà essere rimossa senza diritti di amministratore.
it.GemeinsamHinweis=Nota: la cartella «Daten» è condivisa da tutti gli utenti di questo PC.
it.TresorTyp=Cassaforte KeePass

pt.DatenTitel=Local dos dados
pt.DatenUntertitel=Onde o Cardfold deve guardar as configurações e o cache?
pt.DatenHinweis=Seus cofres ficam sempre onde você os salva. No perfil do usuário, cada usuário do Windows tem suas próprias configurações. A pasta “Daten”, ao lado do programa, mantém tudo junto. Portátil significa: apenas extrair, sem menu Iniciar, registro do Windows nem desinstalador.
pt.DatenProfil=No perfil do usuário (%APPDATA%\Cardfold) – recomendado
pt.DatenOrdner=Não usar AppData: pasta “Daten” ao lado do programa
pt.DatenPortabel=Portátil (p. ex., para um pen drive)
pt.PortabelOrdner=Cardfold portátil
pt.NurAdminTitel=Esta pasta exige direitos de administrador
pt.NurAdminText=Só é possível gravar em “%1” com direitos de administrador.%n%nCom direitos de administrador, o instalador reinicia e instala para todos os usuários.
pt.MitAdmin=Instalar com direitos de administrador
pt.AndererOrdner=Escolher outra pasta
pt.NurAdminPortabel=Só é possível gravar nesta pasta com direitos de administrador. Uma versão portátil não conseguiria salvar nada nela – escolha outra pasta.
pt.OrdnerHatDaten=Nesta pasta há um Cardfold com pasta de dados própria (cardfold.ini). Ela continuará sendo usada.
pt.OrdnerHatInstallation=Há um programa instalado nesta pasta (com desinstalador). Para a versão portátil, escolha outra pasta.
pt.BitteSchliessen=O Cardfold ainda está aberto, talvez só como ícone ao lado do relógio. Encerre-o e tente novamente.
pt.NochOffen=O Cardfold ainda está aberto. Feche-o e inicie o instalador novamente.
pt.FirewallMitAdmin=Firewall: liberação para Cardfold.exe e as portas de sincronização 47820/47821, só em redes privadas e só para dispositivos da própria rede (sincronização com o celular).
pt.FirewallOhneAdmin=Firewall: nenhuma regra será criada. O próprio Windows pergunta na primeira sincronização com o celular (permita somente redes privadas). Essa regra não pode ser removida depois sem direitos de administrador.
pt.GemeinsamHinweis=Observação: a pasta “Daten” é compartilhada por todos os usuários deste PC.
pt.TresorTyp=Cofre do KeePass

nl.DatenTitel=Locatie van de gegevens
nl.DatenUntertitel=Waar moet Cardfold instellingen en cache bewaren?
nl.DatenHinweis=Je kluizen blijven altijd op de plek waar je ze opslaat. In het gebruikersprofiel heeft elke Windows-gebruiker eigen instellingen. De map “Daten” naast het programma houdt alles bij elkaar. Draagbaar betekent: alleen uitpakken, zonder startmenu, register en verwijderprogramma.
nl.DatenProfil=In het gebruikersprofiel (%APPDATA%\Cardfold) – aanbevolen
nl.DatenOrdner=AppData niet gebruiken: map “Daten” naast het programma
nl.DatenPortabel=Draagbaar (bijv. voor een usb-stick)
nl.PortabelOrdner=Cardfold draagbaar
nl.NurAdminTitel=Voor deze map zijn beheerdersrechten nodig
nl.NurAdminText=Schrijven naar “%1” kan alleen met beheerdersrechten.%n%nMet beheerdersrechten start het installatieprogramma opnieuw en installeert het voor alle gebruikers.
nl.MitAdmin=Met beheerdersrechten installeren
nl.AndererOrdner=Andere map kiezen
nl.NurAdminPortabel=Schrijven naar deze map kan alleen met beheerdersrechten. Een draagbare versie zou daar niets kunnen opslaan – kies een andere map.
nl.OrdnerHatDaten=In deze map staat Cardfold met een eigen gegevensmap (cardfold.ini). Die blijft in gebruik.
nl.OrdnerHatInstallation=In deze map is een programma geïnstalleerd (met verwijderprogramma). Kies voor de draagbare versie een andere map.
nl.BitteSchliessen=Cardfold is nog geopend, misschien alleen als pictogram naast de klok. Sluit het helemaal af en probeer het opnieuw.
nl.NochOffen=Cardfold is nog geopend. Sluit het en start het installatieprogramma daarna opnieuw.
nl.FirewallMitAdmin=Firewall: toegang voor Cardfold.exe en de synchronisatiepoorten 47820/47821, alleen voor privénetwerken en alleen voor apparaten in je eigen netwerk (synchronisatie met de telefoon).
nl.FirewallOhneAdmin=Firewall: er wordt geen regel aangemaakt. Windows vraagt er zelf om bij de eerste synchronisatie met de telefoon (sta alleen privénetwerken toe). Die regel kan zonder beheerdersrechten niet meer worden verwijderd.
nl.GemeinsamHinweis=Let op: de map “Daten” wordt gedeeld door alle gebruikers van deze pc.
nl.TresorTyp=KeePass-kluis

pl.DatenTitel=Miejsce przechowywania danych
pl.DatenUntertitel=Gdzie Cardfold ma przechowywać ustawienia i pamięć podręczną?
pl.DatenHinweis=Twoje sejfy zawsze pozostają tam, gdzie je zapiszesz. W profilu użytkownika każdy użytkownik Windows ma własne ustawienia. Folder „Daten” obok programu trzyma wszystko razem. Wersja przenośna oznacza: tylko rozpakowanie, bez menu Start, rejestru i dezinstalatora.
pl.DatenProfil=W profilu użytkownika (%APPDATA%\Cardfold) – zalecane
pl.DatenOrdner=Nie używaj AppData: folder „Daten” obok programu
pl.DatenPortabel=Wersja przenośna (np. na pendrive)
pl.PortabelOrdner=Cardfold przenośny
pl.NurAdminTitel=Ten folder wymaga uprawnień administratora
pl.NurAdminText=Zapis w „%1” jest możliwy tylko z uprawnieniami administratora.%n%nZ uprawnieniami administratora instalator uruchomi się ponownie i zainstaluje program dla wszystkich użytkowników.
pl.MitAdmin=Zainstaluj jako administrator
pl.AndererOrdner=Wybierz inny folder
pl.NurAdminPortabel=Zapis w tym folderze jest możliwy tylko z uprawnieniami administratora. Wersja przenośna nie mogłaby tam niczego zapisać – wybierz inny folder.
pl.OrdnerHatDaten=W tym folderze znajduje się Cardfold z własnym folderem danych (cardfold.ini). Będzie on nadal używany.
pl.OrdnerHatInstallation=W tym folderze jest zainstalowany program (z dezinstalatorem). Dla wersji przenośnej wybierz inny folder.
pl.BitteSchliessen=Cardfold jest jeszcze uruchomiony, być może tylko jako ikona obok zegara. Zakończ go i spróbuj ponownie.
pl.NochOffen=Cardfold jest jeszcze uruchomiony. Zamknij go, a potem uruchom instalator ponownie.
pl.FirewallMitAdmin=Zapora: reguła dla Cardfold.exe i portów synchronizacji 47820/47821, tylko dla sieci prywatnych i tylko dla urządzeń we własnej sieci (synchronizacja z telefonem).
pl.FirewallOhneAdmin=Zapora: żadna reguła nie zostanie utworzona. Przy pierwszej synchronizacji z telefonem Windows sam zapyta o zgodę (zezwól tylko na sieci prywatne). Tej reguły nie można potem usunąć bez uprawnień administratora.
pl.GemeinsamHinweis=Uwaga: folder „Daten” jest wspólny dla wszystkich użytkowników tego komputera.
pl.TresorTyp=Sejf KeePass

ja.DatenTitel=データの保存場所
ja.DatenUntertitel=Cardfold の設定とキャッシュをどこに保存しますか？
ja.DatenHinweis=保管庫は、常にご自身で保存した場所に残ります。ユーザープロファイルに保存すると、Windows のユーザーごとに個別の設定になります。プログラムと同じ場所の「Daten」フォルダーを使うと、すべてを 1 か所にまとめられます。ポータブルの場合は展開するだけで、スタートメニュー、レジストリ、アンインストーラーには登録しません。
ja.DatenProfil=ユーザープロファイル内（%APPDATA%\Cardfold）– 推奨
ja.DatenOrdner=AppData を使用しない：プログラムと同じ場所の「Daten」フォルダー
ja.DatenPortabel=ポータブル（USB メモリなど）
ja.PortabelOrdner=Cardfold ポータブル
ja.NurAdminTitel=このフォルダーには管理者権限が必要です
ja.NurAdminText=「%1」に書き込むには管理者権限が必要です。%n%n管理者権限を使用する場合、セットアップを再起動し、すべてのユーザー用にインストールします。
ja.MitAdmin=管理者権限でインストール
ja.AndererOrdner=別のフォルダーを選択
ja.NurAdminPortabel=このフォルダーに書き込むには管理者権限が必要です。ポータブル版はここに何も保存できないため、別のフォルダーを選択してください。
ja.OrdnerHatDaten=このフォルダーには、専用のデータフォルダーを使う Cardfold があります（cardfold.ini）。このデータフォルダーを引き続き使用します。
ja.OrdnerHatInstallation=このフォルダーにはプログラムがインストールされています（アンインストーラーあり）。ポータブル版には別のフォルダーを選択してください。
ja.BitteSchliessen=Cardfold がまだ実行中です（時計の横のアイコンだけの場合もあります）。終了してから、もう一度お試しください。
ja.NochOffen=Cardfold がまだ実行中です。終了してから、セットアップをもう一度起動してください。
ja.FirewallMitAdmin=ファイアウォール：Cardfold.exe と同期用ポート 47820/47821 を許可します。プライベートネットワークと、自分のネットワーク内のデバイスのみが対象です（スマートフォンとの同期用）。
ja.FirewallOhneAdmin=ファイアウォール：規則は作成しません。スマートフォンと初めて同期するときに、Windows が確認します（プライベートネットワークだけを許可してください）。この規則は、管理者権限がないと削除できません。
ja.GemeinsamHinweis=注意：「Daten」フォルダーは、この PC のすべてのユーザーで共有されます。
ja.TresorTyp=KeePass 保管庫

ko.DatenTitel=데이터 저장 위치
ko.DatenUntertitel=Cardfold의 설정과 캐시를 저장할 위치를 선택하세요.
ko.DatenHinweis=보관함은 항상 직접 저장한 위치에 그대로 있습니다. 사용자 프로필을 선택하면 Windows 사용자마다 별도의 설정을 사용합니다. 프로그램 옆의 “Daten” 폴더를 선택하면 모든 데이터가 한곳에 모입니다. 휴대용은 시작 메뉴, 레지스트리, 제거 프로그램 없이 압축만 푸는 방식입니다.
ko.DatenProfil=사용자 프로필(%APPDATA%\Cardfold) – 권장
ko.DatenOrdner=AppData 사용 안 함: 프로그램 옆의 “Daten” 폴더
ko.DatenPortabel=휴대용(예: USB 메모리)
ko.PortabelOrdner=Cardfold 휴대용
ko.NurAdminTitel=이 폴더에는 관리자 권한이 필요합니다
ko.NurAdminText=“%1” 폴더에는 관리자 권한이 있어야만 쓸 수 있습니다.%n%n관리자 권한을 사용하면 설치 프로그램이 다시 시작되어 모든 사용자용으로 설치합니다.
ko.MitAdmin=관리자 권한으로 설치
ko.AndererOrdner=다른 폴더 선택
ko.NurAdminPortabel=이 폴더에는 관리자 권한이 있어야만 쓸 수 있습니다. 휴대용 버전은 여기에 아무것도 저장할 수 없으므로 다른 폴더를 선택하세요.
ko.OrdnerHatDaten=이 폴더에는 자체 데이터 폴더를 사용하는 Cardfold(cardfold.ini)가 있습니다. 이 데이터 폴더를 계속 사용합니다.
ko.OrdnerHatInstallation=이 폴더에는 프로그램이 설치되어 있습니다(제거 프로그램 포함). 휴대용 버전은 다른 폴더를 선택하세요.
ko.BitteSchliessen=Cardfold 프로그램이 아직 실행 중입니다. 시계 옆의 아이콘으로만 표시될 수도 있습니다. 종료한 다음 다시 시도하세요.
ko.NochOffen=Cardfold가 아직 실행 중입니다. 종료한 다음 설치 프로그램을 다시 시작하세요.
ko.FirewallMitAdmin=방화벽: Cardfold.exe와 동기화 포트 47820/47821을 허용합니다. 개인 네트워크와 내 네트워크에 있는 기기에만 적용됩니다(휴대전화와 동기화).
ko.FirewallOhneAdmin=방화벽: 규칙을 만들지 않습니다. 휴대전화와 처음 동기화할 때 Windows가 직접 묻습니다(개인 네트워크만 허용하세요). 이 규칙은 관리자 권한 없이는 다시 제거할 수 없습니다.
ko.GemeinsamHinweis=참고: “Daten” 폴더는 이 PC의 모든 사용자가 함께 사용합니다.
ko.TresorTyp=KeePass 보관함






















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
  NeuStart, Beendet, Fertig, Gefragt: Boolean;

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
  Still: Boolean;
begin
  Result := True;
  { Cardfold ohne Fenster (Symbol im Infobereich, nur noch für den Browser da) beendet sich auf dieses Zeichen selbst. }
  CreateMutex('CardfoldBitteBeenden');
  Still := False;
  if not IsUninstaller then Still := WizardSilent;
  if Still then
    begin
      { Cardfold wartet auf dieses Zeichen und beendet sich dann selbst (src/update.rs). }
      CreateMutex('CardfoldUpdateBereit');
      for I := 1 to 360 do
        if CardfoldLaeuft then Sleep(250) else break;
    end
  else
    for I := 1 to 24 do
      if CardfoldLaeuft then Sleep(250) else break;
  while Result and CardfoldLaeuft do
    Result := SuppressibleMsgBox(CustomMessage('BitteSchliessen'), mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  Gefragt := True;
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
  if not Gefragt or Fertig or CardfoldLaeuft then exit;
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
