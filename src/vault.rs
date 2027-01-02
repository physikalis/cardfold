//! KDBX-4-Tresor mit derselben Abbildung wie kdbx_vault.dart:
//! Felder als String-Felder, Design als JSON in „Cardfold Design“, Typ in
//! „Cardfold Type“, eigene Typen/gelernte BINs in meta.customData, Papierkorb =
//! KDBX-Papierkorb, Favorit in entry.customData „cardfold.favorite“.

use crate::design::CardDesign;
use crate::types::*;
use chrono::{Datelike, Local, NaiveDateTime, Utc};
use keepass::config::{DatabaseConfig, KdfConfig};
use keepass::db::{CustomDataItem, CustomDataValue, EntryId, GroupId, Times, Value};
use keepass::{Database, DatabaseKey};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

// Zeitangaben zu Passwörtern (Sicherheitsübersicht), eigenes Kindmodul mit Zugriff auf die Datenbank
#[path = "vault_zeiten.rs"] mod zeiten;
pub use zeiten::PwZeiten;

const KEY_TYPES: &str = "cardfold.types";
const KEY_BINS: &str = "cardfold.bins";
const KEY_FAV: &str = "cardfold.favorite";
const STANDARD_KEYS: [&str; 5] = ["Title", "UserName", "Password", "URL", "Notes"];
const TRASH_DAYS: i64 = 30;

#[derive(Clone, Debug)]
pub struct Entry {
    pub uuid: String,
    pub type_id: String,
    pub title: String,
    pub values: HashMap<String, String>,
    pub design: Option<CardDesign>,
    pub attachments: Vec<String>,
    pub tags: Vec<String>,
    pub favorite: bool,
    pub in_trash: bool,
    pub created: NaiveDateTime,
    pub modified: NaiveDateTime,
    /// Zeitpunkt des Verschiebens in den Papierkorb.
    pub moved: Option<NaiveDateTime>,
    /// Ordner (KDBX-Gruppe, Base64-UUID); leer = oberste Ebene.
    pub folder: String,
    /// Felder, die in der KDBX geschützt gespeichert sind (z. B. fremde geheime Zusatzfelder aus KeePass):
    /// Cardfold zeigt sie verdeckt, auch wenn sie zu keinem Kartentyp gehören.
    pub protected: HashSet<String>,
}

/// Ordner = KDBX-Gruppe. KeePassXC zeigt dieselben Ordner (mit Banklogo bzw. eigenem Bild als Gruppensymbol).
#[derive(Clone, Debug)]
pub struct Folder {
    pub uuid: String,
    pub name: String,
    /// Elternordner; leer = oberste Ebene.
    pub parent: String,
    /// "" = Ordnersymbol, "sym:<Name>", "bank:<Bank-Kennung>", "img" (eigenes Bild = Gruppensymbol)
    pub icon: String,
    /// Bilddaten des Gruppensymbols (PNG), falls vorhanden.
    pub icon_png: Option<Vec<u8>>,
}

impl Entry {
    pub fn get(&self, k: &str) -> Option<&str> { self.values.get(k).map(String::as_str).filter(|v| !v.is_empty()) }
    pub fn set(&mut self, k: &str, v: &str) {
        if v.is_empty() { self.values.remove(k); } else { self.values.insert(k.into(), v.into()); }
    }
}

/// Ein Schritt eines Imports: Eintrag anlegen oder ändern.
/// Einheitliche Schreibweise eines Eintrags: KeePassXC ergänzt beim Speichern leere Standardfelder,
/// Auto-Type „an“ und `_LAST_MODIFIED`, ohne den Änderungszeitpunkt zu ändern. Ohne Angleichung hält
/// die Zusammenführung beide Fassungen für verschieden und verdoppelt den Verlauf bei jedem Abgleich.
fn canon_entry(e: &mut keepass::db::Entry) -> bool {
    let mut ch = false;
    for k in ["UserName", "Password", "URL", "Notes"] {
        if e.fields.get(k).is_some_and(|v| v.is_empty()) { e.fields.remove(k); ch = true; }
    }
    if e.autotype.as_ref().is_some_and(|a| a.enabled && a.default_sequence.is_none() && a.associations.is_empty()
        && a.data_transfer_obfuscation == keepass::db::DataTransferObfuscation::None) { e.autotype = None; ch = true; }
    if e.custom_data.remove("_LAST_MODIFIED").is_some() { ch = true; }
    // Die Bibliothek liest Werte wie „true“ als Base64 ein (Binary [b6 bb 9e]), im Speicher stehen sie als Text.
    // Beides ergibt dasselbe XML; als Text vereinheitlicht, damit gleiche Stände gleich bleiben. Kein Speichergrund.
    for item in e.custom_data.values_mut() {
        if let Some(CustomDataValue::Binary(_)) = item.value {
            item.value = cd_text(item.value.as_ref()).map(CustomDataValue::String);
        }
    }
    ch
}

/// Gleicher Stand eines Eintrags: gleicher Änderungszeitpunkt und gleicher Inhalt. Ortsangaben
/// (vorheriger Ordner, Zeitpunkt des Verschiebens) zählen nicht: die kennt nicht jedes Gerät gleich.
fn same_version(a: &keepass::db::Entry, b: &keepass::db::Entry) -> bool {
    let att = |e: &keepass::db::Entry| {
        let s = format!("{e:?}");
        let i = s.find("attachments: ").unwrap_or(0);
        let j = s[i..].find(", previous_parent_group").map_or(s.len(), |j| i + j);
        s[i..j].to_string()
    };
    a.times.last_modification == b.times.last_modification && a.times.expiry == b.times.expiry && a.times.expires == b.times.expires
        && a.fields == b.fields && a.autotype == b.autotype && a.tags == b.tags && a.custom_data == b.custom_data
        && a.icon() == b.icon() && a.foreground_color == b.foreground_color && a.background_color == b.background_color
        && a.override_url == b.override_url && a.quality_check == b.quality_check && att(a) == att(b)
}

/// Alle Einträge angleichen und den Verlauf aufräumen: doppelte Stände (gleicher Zeitpunkt, gleicher Inhalt)
/// und Kopien des aktuellen Stands entfernen, höchstens `max` Stände behalten (KeePass: -1 = unbegrenzt).
pub(crate) fn tidy_db(db: &mut Database) -> bool {
    let max = match db.meta.history_max_items { Some(n) if n < 0 => usize::MAX, Some(n) => n as usize, None => 10 };
    let ids: Vec<EntryId> = db.iter_all_entries().map(|e| e.id()).collect();
    let mut changed = false;
    for id in ids {
        let Some(mut e) = db.entry_mut(id) else { continue };
        if canon_entry(&mut e) { changed = true; }
        let Some(h) = e.history.as_ref() else { continue };
        let old = h.get_entries().clone();
        let cur = { let mut c: keepass::db::Entry = (*e).clone(); c.history = None; c };
        let mut kept: Vec<keepass::db::Entry> = Vec::with_capacity(old.len().min(max));
        let mut dirty = false;
        for mut x in old.iter().cloned() {
            if canon_entry(&mut x) { dirty = true; }
            if same_version(&x, &cur) || kept.iter().any(|k| same_version(k, &x)) || kept.len() >= max { dirty = true; continue; }
            kept.push(x);
        }
        if !dirty { continue; }
        // add_entry setzt vorn ein: von alt nach neu einfügen, damit die Reihenfolge (neueste zuerst) bleibt.
        let mut nh = keepass::db::History::default();
        for x in kept.into_iter().rev() { nh.add_entry(x); }
        e.history = Some(nh);
        changed = true;
    }
    changed
}

pub struct ImportOp {
    pub entry: Entry,
    /// Felder aus `entry` übernehmen (sonst nur Verlauf ergänzen).
    pub write: bool,
    /// Bisherigen Stand vor dem Ändern in den Verlauf legen.
    pub snapshot: bool,
    /// Weitere ältere Passwörter (älteste zuerst) für den Verlauf.
    pub old_passwords: Vec<String>,
}

#[derive(Debug)]
pub enum VaultError { WrongPassword, Io(String), Other(String) }

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { VaultError::WrongPassword => write!(f, "{}", crate::i18n::t("errVaultWrongPassword")), VaultError::Io(s) | VaultError::Other(s) => write!(f, "{s}") }
    }
}

/// Zusammengesetzter Schlüssel: Hauptpasswort plus optionale Schlüsseldatei.
fn make_key(password: &str, keyfile: Option<&[u8]>) -> Result<DatabaseKey, VaultError> {
    let k = DatabaseKey::new().with_password(password);
    match keyfile {
        Some(b) => k.with_keyfile(&mut &b[..]).map_err(|e| VaultError::Other(format!("{}: {e}", crate::i18n::t("keyfile")))),
        None => Ok(k),
    }
}

pub fn standard_kdf() -> KdfConfig {
    KdfConfig::Argon2 { iterations: 2, memory: 32 * 1024 * 1024, parallelism: 2, version: argon2::Version::Version13 }
}

pub struct Vault {
    pub path: PathBuf,
    db: Database,
    password: String,
    pub dirty: bool,
    /// Zählt jedes Speichern (für den Abgleich).
    pub generation: u64,
    pub backup_issue: Option<String>,
    pending: HashMap<String, EntryId>,
    undecodable_design: HashSet<String>,
    /// Inhalt der Schlüsseldatei (zweiter Faktor wie bei KeePassXC), falls gesetzt.
    keyfile: Option<Vec<u8>>,
    /// Prüfsumme der Datei, wie dieser Tresor sie zuletzt gelesen oder geschrieben hat (None = nie abgelegt).
    stand: Option<[u8; 32]>,
    /// Änderungszeit und Größe der Datei zu diesem Stand (schnelle Vorprüfung auf fremde Änderungen)
    zeit: Option<(std::time::SystemTime, u64)>,
    /// Beim letzten Speichern wurden Änderungen eines anderen Programms oder Geräts übernommen (die Oberfläche meldet es).
    pub zusammengefuehrt: bool,
    /// Passwort der Datei auf der Platte, solange ein neues noch nicht gespeichert ist.
    datei_passwort: Option<String>,
}

fn pruefsumme(b: &[u8]) -> [u8; 32] { use sha2::Digest; sha2::Sha256::digest(b).into() }

fn dateizeit(p: &Path) -> Option<(std::time::SystemTime, u64)> { let m = std::fs::metadata(p).ok()?; Some((m.modified().ok()?, m.len())) }

/// Datei vollständig ersetzen. Die alte bleibt stehen, bis die neue sie ablöst; Virenscanner und
/// Cloud-Programme halten sie manchmal kurz fest, deshalb mehrere Versuche.
fn ersetzen(pfad: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    use std::io::Write;
    // Immer nur einer: Die Zwischendatei heißt für jeden Schreibenden gleich.
    static EINER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _einer = EINER.lock().unwrap_or_else(|e| e.into_inner());
    let io = |e: std::io::Error| VaultError::Io(e.to_string());
    let tmp = pfad.with_extension("kdbx.cardfold-tmp");
    let schreiben = || -> std::io::Result<()> { let mut f = std::fs::File::create(&tmp)?; f.write_all(bytes)?; f.sync_all() };
    if let Err(e) = schreiben() { let _ = std::fs::remove_file(&tmp); return Err(io(e)); }
    for versuch in 0.. {
        match std::fs::rename(&tmp, pfad) {
            Ok(()) => return Ok(()),
            Err(_) if versuch < 10 => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => { let _ = std::fs::remove_file(&tmp); return Err(io(e)); }
        }
    }
    unreachable!()
}

/// CustomData-Wert als Text. Die Bibliothek liest jeden Wert, der zufällig gültiges Base64 ist
/// (z. B. „true“), als Binärdaten; das wird hier wieder in den ursprünglichen Text zurückgewandelt.
fn cd_text(v: Option<&CustomDataValue>) -> Option<String> {
    use base64::Engine;
    match v? {
        CustomDataValue::String(s) => Some(s.clone()),
        CustomDataValue::Binary(b) => Some(base64::engine::general_purpose::STANDARD.encode(b)),
    }
}

fn gid_b64(id: GroupId) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(id.uuid().as_bytes())
}

const KEY_FOLDER_ICON: &str = "cardfold.icon";

/// Eigene Änderungen (`basis` → `work`) auf den inzwischen neueren Stand `jetzt` übertragen.
fn zusammen(basis: &Entry, work: &Entry, mut jetzt: Entry) -> Entry {
    for k in basis.values.keys().chain(work.values.keys()) {
        if work.get(k) != basis.get(k) { jetzt.set(k, work.get(k).unwrap_or("")); }
    }
    if work.title != basis.title { jetzt.title = work.title.clone(); }
    if work.type_id != basis.type_id { jetzt.type_id = work.type_id.clone(); }
    if work.design != basis.design { jetzt.design = work.design.clone(); }
    if work.favorite != basis.favorite { jetzt.favorite = work.favorite; }
    if work.folder != basis.folder { jetzt.folder = work.folder.clone(); }
    jetzt.tags.retain(|t| work.tags.contains(t) || !basis.tags.contains(t));
    for t in &work.tags { if !basis.tags.contains(t) && !jetzt.tags.contains(t) { jetzt.tags.push(t.clone()); } }
    jetzt.protected.extend(work.protected.iter().cloned());
    jetzt
}

fn uuid_von_b64(s: &str) -> Option<uuid::Uuid> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).ok().and_then(|b| uuid::Uuid::from_slice(&b).ok())
}

fn uuid_b64(id: EntryId) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(id.uuid().as_bytes())
}

impl Vault {
    pub fn create(path: &Path, password: &str, name: &str) -> Result<Vault, VaultError> {
        let mut config = DatabaseConfig::default();
        config.kdf_config = standard_kdf();
        let mut db = Database::with_config(config);
        db.meta.database_name = Some(name.to_string());
        db.root_mut().name = name.to_string();
        db.meta.recyclebin_enabled = Some(true);
        let mut v = Vault { path: path.into(), db, password: password.into(), dirty: true, generation: 0, backup_issue: None, pending: HashMap::new(), undecodable_design: HashSet::new(), keyfile: None, stand: None, zeit: None, zusammengefuehrt: false, datei_passwort: None };
        v.save()?;
        Ok(v)
    }

    pub fn open(path: &Path, password: &str) -> Result<Vault, VaultError> { Self::open_with(path, password, None) }

    /// Öffnen mit Hauptpasswort und optionaler Schlüsseldatei.
    pub fn open_with(path: &Path, password: &str, keyfile: Option<Vec<u8>>) -> Result<Vault, VaultError> {
        let zeit = dateizeit(path);
        let bytes = std::fs::read(path).map_err(|e| VaultError::Io(e.to_string()))?;
        let db = Database::open(&mut &bytes[..], make_key(password, keyfile.as_deref())?).map_err(|e| {
            let s = e.to_string();
            if matches!(e, keepass::db::DatabaseOpenError::Key(_)) || s.to_lowercase().contains("incorrect") { VaultError::WrongPassword } else { VaultError::Other(s) }
        })?;
        let mut v = Vault { path: path.into(), db, password: password.into(), dirty: false, generation: 0, backup_issue: None, pending: HashMap::new(), undecodable_design: HashSet::new(), keyfile, stand: Some(pruefsumme(&bytes)), zeit, zusammengefuehrt: false, datei_passwort: None };
        if !matches!(v.db.config.kdf_config, KdfConfig::Argon2 { .. }) || !matches!(v.db.config.version, keepass::DatabaseVersion::KDB4(_)) {
            v.db.config.kdf_config = standard_kdf();
            v.db.config.version = keepass::DatabaseVersion::KDB4(1);
            v.dirty = true;
        }
        if v.stamp_locations() { v.dirty = true; }
        if v.merge_debit_cards() { v.dirty = true; }
        if tidy_db(&mut v.db) { v.dirty = true; }
        if v.purge_trash() || v.dirty { let _ = v.save(); }
        Ok(v)
    }

    /// Nur lesen, direkt aus Bytes (Browserfassung): nichts wird gespeichert oder umgestellt.
    pub fn open_bytes_readonly(name: &str, bytes: &[u8], password: &str, keyfile: Option<Vec<u8>>) -> Result<Vault, VaultError> {
        let mut db = Database::open(&mut &bytes[..], make_key(password, keyfile.as_deref())?).map_err(|e| {
            let s = e.to_string();
            if matches!(e, keepass::db::DatabaseOpenError::Key(_)) || s.to_lowercase().contains("incorrect") { VaultError::WrongPassword } else { VaultError::Other(s) }
        })?;
        tidy_db(&mut db); // nur im Speicher: aufgeblähter Verlauf soll das Lesen nicht bremsen
        Ok(Vault { path: PathBuf::from(name), db, password: password.into(), dirty: false, generation: 0, backup_issue: None, pending: HashMap::new(), undecodable_design: HashSet::new(), keyfile, stand: None, zeit: None, zusammengefuehrt: false, datei_passwort: None })
    }

    /// Wurzel-UUID in Hex (für den Browser-Anschluss, wie KeePassXC).
    pub fn root_hex(&self) -> String { self.db.root().id().uuid().simple().to_string() }

    pub fn name(&self) -> String {
        self.db.meta.database_name.clone().filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.path.file_stem().map(|s| s.to_string_lossy().into()).unwrap_or_default())
    }

    // ---- Speichern -----------------------------------------------------------------

    pub fn save(&mut self) -> Result<(), VaultError> {
        self.save_lokal()?;
        if let Some(f) = NACH_SPEICHERN.get() { f(&self.path); }
        Ok(())
    }

    /// Schneller Blick ohne Lesen: Hat sich die Datei seit dem Öffnen oder Speichern geändert? Nicht erreichbar zählt als nein.
    pub fn datei_geaendert(&self) -> bool { dateizeit(&self.path).is_some_and(|z| self.zeit != Some(z)) }

    /// Hat ein anderes Programm oder Gerät (zweites Cardfold, KeePassXC, OneDrive) die Datei inzwischen geändert?
    /// Dann beide Stände zusammenführen, statt den fremden zu überschreiben.
    pub fn fremdes_uebernehmen(&mut self) -> Result<(), VaultError> {
        let Some(stand) = self.stand else { return Ok(()) };
        let bytes = match std::fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(VaultError::Io(e.to_string())),
        };
        let neu = pruefsumme(&bytes);
        if neu == stand { return Ok(()); }
        let pw = self.datei_passwort.clone().unwrap_or_else(|| self.password.clone());
        self.einarbeiten(&bytes, &pw).map_err(|e| VaultError::Other(crate::i18n::tf("errVaultChangedOutside", &[("error", &e.to_string())])))?;
        self.stand = Some(neu);
        self.zusammengefuehrt = true;
        Ok(())
    }

    /// Was sich nicht speichern ließ, als Sicherung ablegen: neben dem Tresor, sonst am zweiten Ort.
    pub fn rettungskopie(&self) -> Option<PathBuf> {
        let mut bytes = vec![];
        self.db.save(&mut bytes, make_key(&self.password, self.keyfile.as_deref()).ok()?).ok()?;
        let zweiter = secondary_backup_dir().lock().unwrap().clone().filter(|s| !s.trim().is_empty()).map(PathBuf::from);
        [Some(backup_dir_for(&self.path, None)), zweiter.map(|z| backup_dir_for(&self.path, Some(&z)))].into_iter().flatten().find_map(|d| {
            std::fs::create_dir_all(&d).ok()?;
            let ziel = d.join(format!("{}.kdbx", stamp()));
            ersetzen(&ziel, &bytes).ok().map(|_| ziel)
        })
    }

    fn save_lokal(&mut self) -> Result<(), VaultError> {
        self.fremdes_uebernehmen()?;
        // Die Bibliothek schreibt nur KDBX 4.1; ältere 4.x-Dateien (z. B. aus der Flutter-Fassung) werden angehoben.
        let _ = self.db.upgrade();
        let mut bytes = Vec::new();
        self.db.save(&mut bytes, make_key(&self.password, self.keyfile.as_deref())?).map_err(|e| VaultError::Other(e.to_string()))?;
        self.backup_issue = backup_before_save(&self.path);
        ersetzen(&self.path, &bytes)?;
        self.stand = Some(pruefsumme(&bytes));
        self.zeit = dateizeit(&self.path);
        self.datei_passwort = None;
        self.dirty = false;
        self.generation += 1;
        Ok(())
    }

    fn changed(&mut self) -> Result<(), VaultError> { self.dirty = true; self.save() }

    // ---- Einträge ------------------------------------------------------------------

    fn trash_id(&self) -> Option<GroupId> { self.db.recycle_bin().map(|g| g.id()) }

    fn in_group(&self, mut g: Option<GroupId>, target: GroupId) -> bool {
        while let Some(id) = g {
            if id == target { return true; }
            g = self.db.group(id).and_then(|x| x.parent().map(|p| p.id()));
        }
        false
    }

    fn templates_group(&self) -> Option<GroupId> {
        self.db.meta.entry_templates_group.map(GroupId::from_uuid)
    }

    fn find(&self, uuid: &str) -> Option<EntryId> {
        self.db.iter_all_entries().find(|e| uuid_b64(e.id()) == uuid).map(|e| e.id())
    }

    fn to_entry(&mut self, id: EntryId, in_trash: bool) -> Entry {
        let e = self.db.entry(id).unwrap();
        let mut values = HashMap::new();
        let mut protected = HashSet::new();
        let (mut title, mut type_id, mut design_json) = (String::new(), None, None);
        for (k, v) in &e.fields {
            let s: &str = v.get();
            if v.is_protected() { protected.insert(k.clone()); }
            match k.as_str() {
                "Title" => title = s.to_string(),
                F_TYPE => type_id = Some(s.to_string()),
                F_DESIGN => design_json = Some(s.to_string()),
                _ => { if !s.is_empty() { values.insert(k.clone(), s.to_string()); } }
            }
        }
        let uuid = uuid_b64(id);
        let mut design = None;
        if let Some(j) = design_json.filter(|j| !j.is_empty()) {
            match CardDesign::parse(&j) {
                Some(d) => { design = Some(d); self.undecodable_design.remove(&uuid); }
                None => { self.undecodable_design.insert(uuid.clone()); }
            }
        }
        let e = self.db.entry(id).unwrap();
        let created = e.times.creation.unwrap_or_default();
        let parent = e.parent().id();
        let folder = if in_trash || parent == self.db.root().id() { String::new() } else { gid_b64(parent) };
        let e = self.db.entry(id).unwrap();
        let mut type_id = type_id.filter(|t| !t.is_empty()).unwrap_or("login".into());
        // Frühere Debitkarte: als Bankkarte zeigen, Kartenart „debit“ (auch nur lesend, z. B. im Leser).
        if type_id == OLD_DEBIT_TYPE {
            type_id = "credit_card".into();
            values.entry("Card Kind".to_string()).or_insert_with(|| "debit".into());
        }
        Entry {
            folder,
            uuid,
            type_id,
            title,
            values,
            design,
            attachments: e.attachments_named().map(|(n, _)| n.to_string()).collect(),
            tags: e.tags.iter().flat_map(|t| t.split([';', ','])).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
            favorite: cd_text(e.custom_data.get(KEY_FAV).and_then(|c| c.value.as_ref())).as_deref() == Some("true"),
            in_trash,
            created,
            modified: e.times.last_modification.unwrap_or(created),
            moved: e.times.location_changed,
            protected,
        }
    }

    /// (lebende Einträge, Papierkorb)
    pub fn entries(&mut self) -> (Vec<Entry>, Vec<Entry>) {
        let trash = self.trash_id();
        let tpl = self.templates_group();
        let ids: Vec<(EntryId, GroupId)> = self.db.iter_all_entries().map(|e| (e.id(), e.parent().id())).collect();
        let (mut live, mut bin) = (vec![], vec![]);
        for (id, parent) in ids {
            if tpl.is_some_and(|t| self.in_group(Some(parent), t)) { continue; }
            let it = trash.is_some_and(|t| self.in_group(Some(parent), t));
            let e = self.to_entry(id, it);
            if it { bin.push(e) } else { live.push(e) }
        }
        (live, bin)
    }

    pub fn new_entry(&mut self, type_id: &str) -> Entry {
        let t = self.type_by_id(type_id);
        let now = Utc::now().naive_utc();
        let id = EntryId::new();
        let mut values = HashMap::new();
        for f in &t.fields {
            if let Some(d) = f.default_value.as_ref().filter(|d| !d.is_empty()) { values.insert(f.key.clone(), d.clone()); }
        }
        let e = Entry { uuid: uuid_b64(id), type_id: t.id, title: String::new(), values, design: None, attachments: vec![], tags: vec![],
                        favorite: false, in_trash: false, created: now, modified: now, moved: None, folder: String::new(), protected: HashSet::new() };
        self.pending.insert(e.uuid.clone(), id);
        e
    }

    fn apply(&mut self, id: EntryId, c: &Entry) {
        let t = self.type_by_id(&c.type_id);
        let extra_protected: HashSet<String> = parse_extra_fields(c.values.get(EXTRA_FIELDS_KEY).map(String::as_str)).into_iter().filter(|f| f.protected).map(|f| f.key).collect();
        let undecodable = self.undecodable_design.contains(&c.uuid);
        let mut e = self.db.entry_mut(id).unwrap();
        let was_protected = |e: &keepass::db::Entry, k: &str| e.fields.get(k).is_some_and(|v| v.is_protected());
        let put = |e: &mut keepass::db::Entry, k: &str, v: &str, p: bool| {
            e.fields.insert(k.to_string(), if p { Value::protected(v.to_string()) } else { Value::unprotected(v.to_string()) });
        };
        let p = was_protected(&e, "Title");
        put(&mut e, "Title", &c.title, p);
        put(&mut e, F_TYPE, &c.type_id, false);
        match &c.design {
            Some(d) => put(&mut e, F_DESIGN, &d.to_json_string(), false),
            None => { if !undecodable { e.fields.remove(F_DESIGN); } }
        }
        let existing: Vec<String> = e.fields.keys().cloned().collect();
        for k in existing {
            if k == "Title" || k == F_TYPE || k == F_DESIGN { continue; }
            if c.values.get(&k).is_some_and(|v| !v.is_empty()) { continue; }
            // Schon leer gespeichert (z. B. leeres Zusatzfeld aus KeePass): so lassen, es geht nichts verloren.
            if e.fields.get(&k).is_some_and(|v| { let s: &str = v.get(); s.is_empty() }) { continue; }
            if STANDARD_KEYS.contains(&k.as_str()) { let p = was_protected(&e, &k); put(&mut e, &k, "", p); } else { e.fields.remove(&k); }
        }
        for (k, v) in &c.values {
            if k == "Title" || k == F_TYPE || k == F_DESIGN || v.is_empty() { continue; }
            let protect = t.field(k).is_some_and(|f| f.protected) || extra_protected.contains(k) || was_protected(&e, k) || k == "Password" || c.protected.contains(k)
                || crate::types::otp_protected(k);
            // Unverändert (z. B. Passkey-Schlüssel, fremde Felder): nicht neu schreiben, Schutz und Inhalt bleiben, wie sie sind.
            if e.fields.get(k).is_some_and(|x| { let s: &str = x.get(); s == v && x.is_protected() == protect }) { continue; }
            put(&mut e, k, v, protect);
        }
        let tags: Vec<String> = c.tags.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
        if e.tags != tags { e.tags = tags; }
        if c.favorite || e.custom_data.contains_key(KEY_FAV) {
            e.custom_data.insert(KEY_FAV.into(), CustomDataItem { value: Some(CustomDataValue::String(c.favorite.to_string())), last_modification_time: Some(Times::now()) });
        }
        e.times.last_modification = Some(Times::now());
    }

    /// Änderung an einem Eintrag ganz oder gar nicht: Scheitert das Speichern, gilt auch im Speicher wieder der bisherige
    /// Stand. Sonst stünde in der Liste etwas, das nicht in der Datei ist, und ein zweiter Versuch hielte es für erledigt.
    fn ganz_oder_gar_nicht(&mut self, uuid: &str, f: impl FnOnce(&mut Self) -> Result<(), VaultError>) -> Result<(), VaultError> {
        let (dirty, stand) = (self.dirty, self.stand);
        let bisher = self.find(uuid).map(|id| { let e = self.db.entry(id).unwrap(); ((*e).clone(), e.parent().id()) });
        let r = f(self);
        if r.is_err() {
            if let Some(id) = self.find(uuid) {
                match bisher {
                    Some((alt, ordner)) => {
                        let mut e = self.db.entry_mut(id).unwrap();
                        let _ = e.move_to(ordner);
                        *e = alt;
                    }
                    None => { self.db.entry_mut(id).unwrap().remove(); self.pending.insert(uuid.to_string(), id); }
                }
            }
            // Eine inzwischen übernommene fremde Fassung dieses Eintrags wird beim nächsten Speichern noch einmal gelesen.
            (self.dirty, self.stand) = (dirty, stand);
        }
        r
    }

    pub fn upsert(&mut self, c: &Entry) -> Result<(), VaultError> { self.ganz_oder_gar_nicht(&c.uuid, |v| v.upsert_(c)) }

    fn upsert_(&mut self, c: &Entry) -> Result<(), VaultError> {
        let id = match self.find(&c.uuid) {
            Some(id) => id,
            None => {
                let id = self.pending.remove(&c.uuid).ok_or_else(|| VaultError::Other(crate::i18n::t("errVaultUnknownEntry")))?;
                let target = self.folder_gid(&c.folder).unwrap_or_else(|| self.db.root().id());
                let mut g = self.db.group_mut(target).unwrap();
                let mut e = g.add_entry_with_id(id).map_err(|e| VaultError::Other(e.to_string()))?;
                e.times.creation = Some(c.created);
                e.times.location_changed = Some(c.created);
                e.id()
            }
        };
        self.place(id, &c.folder);
        self.apply(id, c);
        self.changed()
    }

    /// Bearbeiteten Eintrag speichern. `basis` ist der Stand, mit dem die Bearbeitung begann: Was ein anderes Gerät seitdem
    /// geändert hat und hier unberührt blieb, bleibt erhalten. Bei Widerspruch gilt die Eingabe, der andere Stand kommt in den Verlauf.
    pub fn speichern_ab(&mut self, basis: &Entry, work: &Entry) -> Result<(), VaultError> { self.ganz_oder_gar_nicht(&work.uuid, |v| v.speichern_ab_(basis, work)) }

    fn speichern_ab_(&mut self, basis: &Entry, work: &Entry) -> Result<(), VaultError> {
        let Some(id) = self.find(&work.uuid) else {
            // Inzwischen endgültig gelöscht (anderes Gerät): mit derselben Kennung wieder anlegen.
            if let (false, Some(u)) = (self.pending.contains_key(&work.uuid), uuid_von_b64(&work.uuid)) {
                self.db.deleted_objects.remove(&u);
                self.pending.insert(work.uuid.clone(), EntryId::from_uuid(u));
            }
            return self.upsert_(work);
        };
        let jetzt = self.to_entry(id, false);
        if jetzt.modified == basis.modified { return self.upsert_(work); }
        let mut e = self.db.entry_mut(id).unwrap();
        let fremd: keepass::db::Entry = (*e).clone();
        e.history.get_or_insert_with(Default::default).add_entry(fremd);
        self.upsert_(&zusammen(basis, work, jetzt))
    }

    /// Viele Importschritte auf einmal, gespeichert wird nur einmal am Ende.
    /// Ein bisheriger Stand kommt wie bei KeePassXC in den Verlauf des Eintrags.
    pub fn import_batch(&mut self, ops: &[ImportOp]) -> Result<usize, VaultError> {
        let now = Utc::now().naive_utc();
        for op in ops {
            let c = &op.entry;
            let existing = self.find(&c.uuid);
            let id = match existing {
                Some(id) => id,
                None => {
                    let Some(id) = self.pending.remove(&c.uuid) else { continue };
                    let target = self.folder_gid(&c.folder).unwrap_or_else(|| self.db.root().id());
                    let mut g = self.db.group_mut(target).unwrap();
                    let mut e = g.add_entry_with_id(id).map_err(|e| VaultError::Other(e.to_string()))?;
                    e.times.creation = Some(c.created);
                    e.times.location_changed = Some(c.created);
                    e.id()
                }
            };
            if op.snapshot && existing.is_some() {
                let mut e = self.db.entry_mut(id).unwrap();
                let base: keepass::db::Entry = (*e).clone();
                e.history.get_or_insert_with(Default::default).add_entry(base);
            }
            if op.write || existing.is_none() {
                self.place(id, &c.folder);
                self.apply(id, c);
            }
            // Ältere Passwörter (älteste zuerst) als Verlaufsstände, zeitlich knapp vor jetzt.
            let n = op.old_passwords.len() as i64;
            if n > 0 {
                let mut e = self.db.entry_mut(id).unwrap();
                let base: keepass::db::Entry = (*e).clone();
                for (i, pw) in op.old_passwords.iter().enumerate() {
                    let mut h = base.clone();
                    h.fields.insert("Password".into(), Value::protected(pw.clone()));
                    h.times.last_modification = Some(now - chrono::Duration::seconds(n + 1 - i as i64));
                    e.history.get_or_insert_with(Default::default).add_entry(h);
                }
                e.times.last_modification = Some(now);
            }
        }
        self.changed()?;
        Ok(ops.len())
    }

    fn ensure_trash(&mut self) -> GroupId {
        if let Some(t) = self.trash_id() { return t; }
        let mut root = self.db.root_mut();
        let mut g = root.add_group();
        g.name = "Recycle Bin".into();
        g.enable_autotype = Some(false);
        g.enable_searching = Some(false);
        let id = g.id();
        self.db.meta.recyclebin_uuid = Some(id.uuid());
        self.db.meta.recyclebin_enabled = Some(true);
        self.db.meta.recyclebin_changed = Some(Times::now());
        id
    }

    pub fn move_to_trash(&mut self, uuid: &str) -> Result<(), VaultError> {
        let Some(id) = self.find(uuid) else { return Ok(()) };
        let bin = self.ensure_trash();
        let parent = self.db.entry(id).unwrap().parent().id();
        if self.in_group(Some(parent), bin) { return Ok(()); }
        let mut e = self.db.entry_mut(id).unwrap();
        let _ = e.move_to(bin);
        e.times.location_changed = Some(Times::now());
        self.changed()
    }

    pub fn restore(&mut self, uuid: &str) -> Result<(), VaultError> {
        let Some(id) = self.find(uuid) else { return Ok(()) };
        let Some(bin) = self.trash_id() else { return Ok(()) };
        let prev = self.db.entry(id).unwrap().previous_parent().map(|g| g.id());
        let root = self.db.root().id();
        let target = prev.filter(|g| *g != bin && !self.in_group(Some(*g), bin) && self.db.group(*g).is_some()).unwrap_or(root);
        let mut e = self.db.entry_mut(id).unwrap();
        let _ = e.move_to(target);
        e.times.location_changed = Some(Times::now());
        self.changed()
    }

    pub fn delete_permanently(&mut self, uuid: &str) -> Result<(), VaultError> {
        if self.pending.remove(uuid).is_some() { return Ok(()); }
        let Some(id) = self.find(uuid) else { return Ok(()) };
        self.db.entry_mut(id).unwrap().track_changes().remove();
        self.undecodable_design.remove(uuid);
        self.changed()
    }

    pub fn empty_trash(&mut self) -> Result<(), VaultError> {
        let (_, bin) = self.entries();
        for e in bin {
            if let Some(id) = self.find(&e.uuid) { self.db.entry_mut(id).unwrap().track_changes().remove(); }
        }
        self.changed()
    }

    // ---- Ordner (KDBX-Gruppen) -----------------------------------------------------

    /// Fehlende Zeitstempel „Ort geändert“ nachtragen (Erstellzeit): Ohne sie übernimmt das Zusammenführen keine Verschiebungen.
    fn stamp_locations(&mut self) -> bool {
        let e_ids: Vec<EntryId> = self.db.iter_all_entries().filter(|e| e.times.location_changed.is_none()).map(|e| e.id()).collect();
        let g_ids: Vec<GroupId> = self.db.iter_all_groups().filter(|g| g.times.location_changed.is_none()).map(|g| g.id()).collect();
        for id in &e_ids { let mut e = self.db.entry_mut(*id).unwrap(); e.times.location_changed = Some(e.times.creation.unwrap_or_else(Times::epoch)); }
        for id in &g_ids { let mut g = self.db.group_mut(*id).unwrap(); g.times.location_changed = Some(g.times.creation.unwrap_or_else(Times::epoch)); }
        !e_ids.is_empty() || !g_ids.is_empty()
    }

    fn folder_gid(&self, uuid: &str) -> Option<GroupId> {
        if uuid.is_empty() { return None; }
        let bin = self.trash_id();
        let tpl = self.templates_group();
        self.db.iter_all_groups().map(|g| g.id())
            .find(|g| gid_b64(*g) == uuid)
            .filter(|g| !bin.is_some_and(|b| self.in_group(Some(*g), b)) && !tpl.is_some_and(|t| self.in_group(Some(*g), t)))
    }

    /// Eintrag in den gewünschten Ordner legen (nur wenn er nicht schon dort liegt; nie aus dem Papierkorb heraus).
    fn place(&mut self, id: EntryId, folder: &str) {
        let target = self.folder_gid(folder).unwrap_or_else(|| self.db.root().id());
        let parent = self.db.entry(id).unwrap().parent().id();
        if parent == target { return; }
        if self.trash_id().is_some_and(|b| self.in_group(Some(parent), b)) { return; }
        let mut e = self.db.entry_mut(id).unwrap();
        let _ = e.track_changes().move_to(target);
    }

    /// Alle Ordner außer Papierkorb und Vorlagen, Eltern vor Kindern, je Ebene alphabetisch.
    pub fn folders(&self) -> Vec<Folder> {
        let bin = self.trash_id();
        let tpl = self.templates_group();
        let mut out = vec![];
        fn walk(v: &Vault, g: GroupId, parent: &str, bin: Option<GroupId>, tpl: Option<GroupId>, out: &mut Vec<Folder>) {
            let Some(gr) = v.db.group(g) else { return };
            let mut kids: Vec<GroupId> = gr.group_ids().filter(|k| Some(*k) != bin && Some(*k) != tpl).collect();
            kids.sort_by_key(|k| v.db.group(*k).map(|x| x.name.to_lowercase()).unwrap_or_default());
            for k in kids {
                let x = v.db.group(k).unwrap();
                let icon = cd_text(x.custom_data.get(KEY_FOLDER_ICON).and_then(|c| c.value.as_ref())).unwrap_or_default();
                let icon_png = x.custom_icon().map(|ci| ci.data.clone());
                let uuid = gid_b64(k);
                out.push(Folder { uuid: uuid.clone(), name: x.name.clone(), parent: parent.to_string(), icon, icon_png });
                walk(v, k, &uuid, bin, tpl, out);
            }
        }
        walk(self, self.db.root().id(), "", bin, tpl, &mut out);
        out
    }

    /// Neuen Ordner anlegen; liefert die Kennung.
    pub fn create_folder(&mut self, name: &str, parent: &str, icon: &str, icon_png: Option<Vec<u8>>) -> Result<String, VaultError> {
        let p = self.folder_gid(parent).unwrap_or_else(|| self.db.root().id());
        let id = {
            let mut g = self.db.group_mut(p).unwrap();
            let mut n = g.add_group();
            n.name = name.trim().to_string();
            n.times.location_changed = Some(Times::now());
            n.id()
        };
        self.style_folder(id, icon, icon_png);
        self.changed()?;
        Ok(gid_b64(id))
    }

    fn style_folder(&mut self, id: GroupId, icon: &str, icon_png: Option<Vec<u8>>) {
        let mut g = self.db.group_mut(id).unwrap();
        if icon.is_empty() { g.custom_data.remove(KEY_FOLDER_ICON); } else {
            g.custom_data.insert(KEY_FOLDER_ICON.into(), CustomDataItem { value: Some(CustomDataValue::String(icon.to_string())), last_modification_time: Some(Times::now()) });
        }
        match icon_png {
            Some(png) => { let same = g.custom_icon_mut().is_some_and(|c| c.data == png); if !same { g.set_icon_custom_new(png); } }
            None => g.set_icon_builtin(48),
        }
        g.times.last_modification = Some(Times::now());
    }

    /// Name, Symbol und Elternordner ändern.
    pub fn update_folder(&mut self, uuid: &str, name: &str, parent: &str, icon: &str, icon_png: Option<Vec<u8>>) -> Result<(), VaultError> {
        let Some(id) = self.folder_gid(uuid) else { return Err(VaultError::Other(crate::i18n::t("errVaultFolderNotFound"))) };
        { let mut g = self.db.group_mut(id).unwrap(); g.name = name.trim().to_string(); }
        self.style_folder(id, icon, icon_png);
        let target = self.folder_gid(parent).unwrap_or_else(|| self.db.root().id());
        let cur = self.db.group(id).unwrap().parent().map(|p| p.id());
        if cur != Some(target) && !self.in_group(Some(target), id) {
            let mut g = self.db.group_mut(id).unwrap();
            let _ = g.track_changes().move_to(target);
        }
        self.changed()
    }

    /// Ordner auflösen: Inhalt (Einträge und Unterordner) rutscht eine Ebene nach oben, nichts wird gelöscht.
    pub fn delete_folder(&mut self, uuid: &str) -> Result<(), VaultError> {
        let Some(id) = self.folder_gid(uuid) else { return Ok(()) };
        let parent = self.db.group(id).unwrap().parent().map(|p| p.id()).unwrap_or_else(|| self.db.root().id());
        let (entries, groups): (Vec<EntryId>, Vec<GroupId>) = { let g = self.db.group(id).unwrap(); (g.entry_ids().collect(), g.group_ids().collect()) };
        for e in entries { let _ = self.db.entry_mut(e).unwrap().track_changes().move_to(parent); }
        for k in groups { let _ = self.db.group_mut(k).unwrap().track_changes().move_to(parent); }
        let _ = self.db.group_mut(id).unwrap().track_changes().remove();
        self.changed()
    }

    /// Auto-Type-Angaben aus der KDBX (wie KeePass/KeePassXC): (aktiv, Standardfolge, [(Fenstermuster, Folge)]).
    pub fn autotype(&self, uuid: &str) -> (bool, Option<String>, Vec<(String, String)>) {
        let Some(id) = self.find(uuid) else { return (true, None, vec![]) };
        match &self.db.entry(id).unwrap().autotype {
            Some(a) => (a.enabled, a.default_sequence.clone().filter(|s| !s.trim().is_empty()),
                        a.associations.iter().map(|x| (x.window.clone(), x.sequence.clone())).collect()),
            None => (true, None, vec![]),
        }
    }

    /// Eintrag in einen Ordner verschieben ("" = oberste Ebene).
    pub fn move_entry(&mut self, uuid: &str, folder: &str) -> Result<(), VaultError> {
        let Some(id) = self.find(uuid) else { return Ok(()) };
        self.place(id, folder);
        self.changed()
    }

    /// Papierkorb-Inhalte älter als 30 Tage löschen.
    fn purge_trash(&mut self) -> bool {
        let Some(bin) = self.trash_id() else { return false };
        let cutoff = Utc::now().naive_utc() - chrono::Duration::days(TRASH_DAYS);
        let old: Vec<EntryId> = self.db.iter_all_entries()
            .filter(|e| self.in_group(Some(e.parent().id()), bin))
            .filter(|e| e.times.location_changed.or(e.times.last_modification).is_some_and(|t| t < cutoff))
            .map(|e| e.id()).collect();
        for id in &old { self.db.entry_mut(*id).unwrap().track_changes().remove(); }
        !old.is_empty()
    }

    // ---- Typen ---------------------------------------------------------------------

    fn custom_types(&self) -> Vec<CardType> {
        match cd_text(self.db.meta.custom_data.get(KEY_TYPES).and_then(|c| c.value.as_ref())) {
            Some(s) => serde_json::from_str::<serde_json::Value>(&s).ok()
                .and_then(|v| v.as_array().map(|a| a.iter().filter_map(CardType::from_json).collect())).unwrap_or_default(),
            _ => vec![],
        }
    }

    /// Eingebaute Typen (ggf. von eigenen gleicher Kennung überlagert) plus eigene.
    pub fn types(&self) -> Vec<CardType> {
        let custom = self.custom_types();
        let mut out: Vec<CardType> = builtin_types().iter().map(|b| custom.iter().find(|t| t.id == b.id).cloned().unwrap_or_else(|| b.clone())).collect();
        out.extend(custom.into_iter().filter(|t| builtin_type(&t.id).is_none() && t.id != OLD_DEBIT_TYPE));
        out
    }

    /// Debitkarten gehen in der Bankkarte auf (ein Typ, Kartenart als Feld): Typ umstellen, Kartenart „debit“
    /// setzen, wo keine steht. Felder einer eigenen Fassung des Debittyps, die die Bankkarte nicht kennt, werden
    /// Zusatzfelder des Eintrags; die eigene Fassung des Debittyps entfällt danach. Verlustfrei, ohne Verlaufseintrag.
    pub(crate) fn merge_debit_cards(&mut self) -> bool {
        let mut list = self.custom_types();
        let own_debit = list.iter().find(|t| t.id == OLD_DEBIT_TYPE).cloned();
        let card = self.type_by_id("credit_card");
        let ids: Vec<EntryId> = self.db.iter_all_entries()
            .filter(|e| e.fields.get(F_TYPE).is_some_and(|v| { let s: &str = v.get(); s == OLD_DEBIT_TYPE })).map(|e| e.id()).collect();
        for id in &ids {
            let mut e = self.db.entry_mut(*id).unwrap();
            e.fields.insert(F_TYPE.into(), Value::unprotected("credit_card".to_string()));
            if e.fields.get("Card Kind").is_none_or(|v| { let s: &str = v.get(); s.trim().is_empty() }) {
                e.fields.insert("Card Kind".into(), Value::unprotected("debit".to_string()));
            }
            if let Some(d) = &own_debit {
                let mut extra = parse_extra_fields(e.fields.get(EXTRA_FIELDS_KEY).map(|v| { let s: &str = v.get(); s.to_string() }).as_deref());
                let before = extra.len();
                let known: Vec<String> = extra.iter().map(|x| x.key.clone()).collect();
                for f in d.fields.iter().filter(|f| card.field(&f.key).is_none() && !known.contains(&f.key)) {
                    let has_value = e.fields.get(&f.key).is_some_and(|v| { let s: &str = v.get(); !s.is_empty() });
                    if !has_value { continue; }
                    let mut x = f.clone();
                    if x.custom_label.is_none() && x.label_key.is_none() { x.custom_label = Some(x.key.clone()); }
                    x.group = "other".into();
                    extra.push(x);
                }
                if extra.len() != before {
                    let s = serde_json::Value::Array(extra.iter().map(FieldDef::to_json).collect()).to_string();
                    e.fields.insert(EXTRA_FIELDS_KEY.into(), Value::unprotected(s));
                }
            }
            e.times.last_modification = Some(Times::now());
        }
        let had_own = own_debit.is_some();
        if had_own {
            list.retain(|t| t.id != OLD_DEBIT_TYPE);
            let s = serde_json::Value::Array(list.iter().map(CardType::to_json).collect()).to_string();
            self.db.meta.custom_data.insert(KEY_TYPES.into(), CustomDataItem { value: Some(CustomDataValue::String(s)), last_modification_time: Some(Times::now()) });
        }
        !ids.is_empty() || had_own
    }

    pub fn type_by_id(&self, id: &str) -> CardType {
        self.types().into_iter().find(|t| t.id == id).unwrap_or_else(|| {
            let mut t = builtin_type("login").cloned().unwrap();
            t.id = id.into();
            t.built_in = false;
            t
        })
    }

    fn write_types(&mut self, list: &[CardType]) -> Result<(), VaultError> {
        let s = serde_json::Value::Array(list.iter().map(CardType::to_json).collect()).to_string();
        let (bisher, dirty, stand) = (self.db.meta.custom_data.get(KEY_TYPES).cloned(), self.dirty, self.stand);
        self.db.meta.custom_data.insert(KEY_TYPES.into(), CustomDataItem { value: Some(CustomDataValue::String(s)), last_modification_time: Some(Times::now()) });
        let r = self.changed();
        // Nicht gespeichert: Es gelten weiter die bisherigen Typen.
        if r.is_err() {
            match bisher { Some(b) => { self.db.meta.custom_data.insert(KEY_TYPES.into(), b); } None => { self.db.meta.custom_data.remove(KEY_TYPES); } }
            (self.dirty, self.stand) = (dirty, stand);
        }
        r
    }

    pub fn save_type(&mut self, t: CardType) -> Result<(), VaultError> {
        let mut list = self.custom_types();
        match list.iter_mut().find(|x| x.id == t.id) { Some(x) => *x = t, None => list.push(t) }
        self.write_types(&list)
    }

    /// Gibt es für diesen (eingebauten) Typ eine eigene, überlagernde Fassung?
    pub fn has_type_override(&self, id: &str) -> bool { self.custom_types().iter().any(|t| t.id == id) }

    pub fn delete_type(&mut self, id: &str) -> Result<(), VaultError> {
        let mut list = self.custom_types();
        if !list.iter().any(|t| t.id == id) { return Ok(()); }
        if builtin_type(id).is_none() {
            let (a, b) = self.entries();
            if a.iter().chain(&b).any(|e| e.type_id == id) { return Err(VaultError::Other(crate::i18n::t("errVaultTypeInUse"))); }
        }
        list.retain(|t| t.id != id);
        self.write_types(&list)
    }

    // ---- Gelernte BINs ---------------------------------------------------------------

    pub fn learned_bins(&self) -> HashMap<String, String> {
        match cd_text(self.db.meta.custom_data.get(KEY_BINS).and_then(|c| c.value.as_ref())) {
            Some(s) => serde_json::from_str(&s).unwrap_or_default(),
            _ => HashMap::new(),
        }
    }

    pub fn learn_bin(&mut self, prefix: &str, bank_id: &str) -> Result<(), VaultError> {
        if !crate::templates::is_valid_bin_prefix(prefix) { return Err(VaultError::Other(crate::i18n::t("errVaultBinPrefix"))); }
        let mut m = self.learned_bins();
        if bank_id.is_empty() { m.remove(prefix); } else { m.insert(prefix.into(), bank_id.into()); }
        let s = serde_json::to_string(&m).unwrap();
        self.db.meta.custom_data.insert(KEY_BINS.into(), CustomDataItem { value: Some(CustomDataValue::String(s)), last_modification_time: Some(Times::now()) });
        self.changed()
    }

    // ---- Anhänge -------------------------------------------------------------------

    pub fn attachment(&self, uuid: &str, name: &str) -> Option<Vec<u8>> {
        let id = self.find(uuid)?;
        let e = self.db.entry(id)?;
        let a = e.attachment_by_name(name)?;
        Some(a.data.get().clone())
    }

    pub fn add_attachment(&mut self, uuid: &str, name: &str, bytes: Vec<u8>) -> Result<(), VaultError> {
        let id = self.find(uuid).ok_or_else(|| VaultError::Other(crate::i18n::t("errVaultEntryNotFound")))?;
        let mut e = self.db.entry_mut(id).unwrap();
        e.remove_attachment_by_name(name);
        e.add_attachment(name, Value::unprotected(bytes));
        self.changed()
    }

    pub fn remove_attachment(&mut self, uuid: &str, name: &str) -> Result<(), VaultError> {
        let Some(id) = self.find(uuid) else { return Ok(()) };
        self.db.entry_mut(id).unwrap().remove_attachment_by_name(name);
        self.changed()
    }

    // ---- Hauptpasswort -----------------------------------------------------------------

    pub fn verify_password(&self, pw: &str) -> bool {
        let (a, b) = (self.password.as_bytes(), pw.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
    }

    /// Ist eine Schlüsseldatei als zweiter Faktor gesetzt?
    pub fn schluesseldatei(&self) -> Option<&[u8]> { self.keyfile.as_deref() }
    pub fn ungespeichert(&self) -> bool { self.dirty }
    pub fn has_keyfile(&self) -> bool { self.keyfile.is_some() }

    /// Schlüsseldatei setzen oder entfernen und sofort neu verschlüsseln.
    pub fn set_keyfile(&mut self, keyfile: Option<Vec<u8>>) -> Result<(), VaultError> {
        if let Some(k) = &keyfile { make_key("", Some(k))?; }
        let old = std::mem::replace(&mut self.keyfile, keyfile);
        self.dirty = true;
        if let Err(e) = self.save() { self.keyfile = old; return Err(e); }
        Ok(())
    }

    /// Hauptpasswort des geöffneten Tresors (für Windows Hello / Fingerabdruck).
    pub fn master_password(&self) -> &str { &self.password }

    pub fn change_password(&mut self, pw: &str) -> Result<(), VaultError> {
        let alt = std::mem::replace(&mut self.password, pw.into());
        self.datei_passwort = Some(alt.clone());
        self.db.meta.master_key_changed = Some(Times::now());
        let r = self.changed();
        // Nicht gespeichert: Es gilt weiter das bisherige Passwort, mit dem die Datei verschlüsselt ist.
        if r.is_err() { self.password = alt; }
        self.datei_passwort = None;
        r
    }

    pub fn rename(&mut self, name: &str) -> Result<(), VaultError> {
        self.db.meta.database_name = Some(name.into());
        self.db.meta.database_name_changed = Some(Times::now());
        self.changed()
    }

    pub fn master_key_changed(&self) -> Option<NaiveDateTime> { self.db.meta.master_key_changed }

    // ---- Abgleich ----------------------------------------------------------------------
    // Gemeinsam (wird mit abgeglichen): cardfold.sync.group (Kennung + Geheimnis), cardfold.sync.devices
    // (öffentliche Schlüssel der gekoppelten Geräte). Nur lokal (wird vor dem Senden entfernt und
    // beim Zusammenführen bewahrt): cardfold.sync.local (eigener privater Schlüssel, Adressen).

    /// Alle Textangaben, deren Name so beginnt: (Rest des Namens, Wert)
    pub fn meta_mit(&self, anfang: &str) -> Vec<(String, String)> {
        let mut l: Vec<(String, String)> = self.db.meta.custom_data.keys().filter_map(|k| Some((k.strip_prefix(anfang)?.to_string(), self.meta_text(k).filter(|w| !w.is_empty())?))).collect();
        l.sort();
        l
    }

    pub fn meta_text(&self, key: &str) -> Option<String> { cd_text(self.db.meta.custom_data.get(key).and_then(|c| c.value.as_ref())) }

    pub fn set_meta_text(&mut self, key: &str, value: Option<String>) {
        match value {
            Some(v) => { self.db.meta.custom_data.insert(key.into(), CustomDataItem { value: Some(CustomDataValue::String(v)), last_modification_time: Some(Times::now()) }); }
            None => { self.db.meta.custom_data.remove(key); }
        }
        self.dirty = true;
    }

    pub fn save_if_dirty(&mut self) -> Result<(), VaultError> { if self.dirty { self.save() } else { Ok(()) } }

    /// Vor dem Verwerfen: noch nicht Geschriebenes speichern; geht das nicht, kommt der Stand in die Sicherungen.
    /// Rückgabe: Meldung, wenn das Speichern misslang.
    pub fn sichern_oder_retten(&mut self) -> Option<String> {
        let e = self.save_if_dirty().err()?;
        let kopie = match self.rettungskopie() {
            Some(p) => crate::i18n::tf("unsavedCopy", &[("path", &p.display().to_string())]),
            None => crate::i18n::t("unsavedLost"),
        };
        Some(format!("{}\n{kopie}", crate::i18n::tf("saveFailed", &[("error", &e.to_string())])))
    }

    /// Kopie zum Senden: ohne lokale Abgleichsdaten, mit Einmalpasswort und leichter Schlüsselableitung
    /// (die Verbindung ist schon verschlüsselt). Rückgabe: (KDBX-Bytes, Einmalpasswort).
    pub fn transfer(&self) -> Result<(Vec<u8>, String), VaultError> {
        let mut db = self.db.clone();
        db.meta.custom_data.retain(|k, _| !k.starts_with(SYNC_LOCAL_PREFIX));
        db.config.kdf_config = KdfConfig::Argon2 { iterations: 1, memory: 1024 * 1024, parallelism: 1, version: argon2::Version::Version13 };
        let _ = db.upgrade();
        let mut raw = [0u8; 24];
        getrandom::fill(&mut raw).map_err(|e| VaultError::Other(e.to_string()))?;
        use base64::Engine;
        let pw = base64::engine::general_purpose::STANDARD.encode(raw);
        let mut bytes = Vec::new();
        db.save(&mut bytes, DatabaseKey::new().with_password(&pw)).map_err(|e| VaultError::Other(e.to_string()))?;
        Ok((bytes, pw))
    }

    /// Übertragene Fassung eines anderen Geräts einarbeiten (KeePass-Zusammenführung über UUIDs,
    /// neuere Fassung gewinnt, ältere wandert in den Verlauf). Geräteliste wird vereinigt.
    /// Rückgabe: Anzahl der Änderungen.
    pub fn merge_transfer(&mut self, bytes: &[u8], pw: &str) -> Result<usize, VaultError> {
        let (n, neu) = self.einarbeiten(bytes, pw)?;
        if neu { self.dirty = true; self.save()?; }
        Ok(n)
    }

    /// Andere Fassung in den Speicher übernehmen, ohne zu speichern: (Zahl der Änderungen, hat sich etwas geändert).
    fn einarbeiten(&mut self, bytes: &[u8], pw: &str) -> Result<(usize, bool), VaultError> {
        // Abgleich über einen Speicherort: Die andere Fassung kann dieselbe Schlüsseldatei verlangen wie dieser Tresor.
        let offen = match (Database::open(&mut &bytes[..], DatabaseKey::new().with_password(pw)), self.keyfile.as_deref()) {
            (Err(_), Some(k)) => Database::open(&mut &bytes[..], make_key(pw, Some(k))?),
            (r, _) => r,
        };
        let mut other = offen.map_err(|e| VaultError::Other(e.to_string()))?;
        tidy_db(&mut other);
        let mut tidied = tidy_db(&mut self.db);
        let before = self.fingerprint();
        let local: Vec<(String, CustomDataItem)> = self.db.meta.custom_data.iter().filter(|(k, _)| k.starts_with(SYNC_LOCAL_PREFIX)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let mine = self.meta_text(KEY_SYNC_DEVICES);
        let theirs = cd_text(other.meta.custom_data.get(KEY_SYNC_DEVICES).and_then(|c| c.value.as_ref()));
        // Getrennt angelegte Tresore haben verschiedene Wurzel- und Papierkorbgruppen; daran bricht die
        // KeePass-Zusammenführung mit einer Panik ab („cannot re-add root“). Deshalb vorher umhängen und
        // die fremde Wurzel für die Dauer der Zusammenführung als gelöscht führen.
        let temp = rebase(&mut other, &self.db);
        let mut db = self.db.clone();
        let added: Vec<_> = temp.into_iter().map(|g| g.uuid()).filter(|u| !db.deleted_objects.contains_key(u)).collect();
        for u in &added { db.deleted_objects.insert(*u, Some(NaiveDateTime::MAX)); }
        // Auf einer Kopie zusammenführen: bricht die Bibliothek trotzdem ab, bleibt der Tresor unverändert und die App läuft weiter.
        let merged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| db.merge(&other).map(|l| (db, l))));
        let (mut db, log) = match merged {
            Ok(Ok(x)) => x,
            Ok(Err(e)) => return Err(VaultError::Other(e.to_string())),
            Err(p) => return Err(VaultError::Other(crate::i18n::tf("errVaultMergeFailed", &[("error", &panic_text(&p))]))),
        };
        for u in &added { db.deleted_objects.remove(u); }
        self.db = db;
        for (k, v) in local { self.db.meta.custom_data.insert(k, v); }
        let union = union_devices(mine.as_deref(), theirs.as_deref());
        if union.is_some() && union != self.meta_text(KEY_SYNC_DEVICES) {
            // Zeitstempel der neueren Liste behalten, damit beide Seiten denselben Stand erreichen.
            let t = [self.db.meta.custom_data.get(KEY_SYNC_DEVICES), other.meta.custom_data.get(KEY_SYNC_DEVICES)].into_iter().flatten().filter_map(|c| c.last_modification_time).max();
            self.db.meta.custom_data.insert(KEY_SYNC_DEVICES.into(), CustomDataItem { value: Some(CustomDataValue::String(union.unwrap())), last_modification_time: t.or(Some(Times::now())) });
        }
        if tidy_db(&mut self.db) { tidied = true; }
        Ok((log.events.len(), self.fingerprint() != before || tidied))
    }

    /// Fassung eines anderen Geräts als eigenen, neuen Tresor übernehmen (eigenes Passwort).
    pub fn adopt(path: &Path, bytes: &[u8], pw: &str, new_password: &str) -> Result<Vault, VaultError> {
        let mut db = Database::open(&mut &bytes[..], DatabaseKey::new().with_password(pw)).map_err(|e| VaultError::Other(e.to_string()))?;
        db.config.kdf_config = standard_kdf();
        db.meta.master_key_changed = Some(Times::now());
        let mut v = Vault { path: path.into(), db, password: new_password.into(), dirty: true, generation: 0, backup_issue: None, pending: HashMap::new(), undecodable_design: HashSet::new(), keyfile: None, stand: None, zeit: None, zusammengefuehrt: false, datei_passwort: None };
        v.save()?;
        Ok(v)
    }

    /// Eigener Geräteschlüssel für diesen Tresor (nur gültig auf derselben Installation;
    /// eine kopierte Datei bekommt auf dem neuen Gerät einen neuen Schlüssel).
    pub fn sync_identity(&self, install_id: &str) -> Option<crate::sync::Identity> {
        self.meta_text(KEY_SYNC_LOCAL).as_deref().and_then(crate::sync::Identity::from_json).filter(|i| i.install_id == install_id)
    }
    pub fn sync_group(&self) -> Option<crate::sync::Group> { self.meta_text(KEY_SYNC_GROUP).as_deref().and_then(crate::sync::Group::from_json) }
    pub fn sync_members(&self) -> Vec<crate::sync::Member> { crate::sync::members_from_json(self.meta_text(KEY_SYNC_DEVICES).as_deref()) }
    pub fn set_sync_members(&mut self, m: &[crate::sync::Member]) { self.set_meta_text(KEY_SYNC_DEVICES, Some(crate::sync::members_to_json(m))); }

    /// Abgleich einrichten: Geräteschlüssel, Gruppe und eigener Eintrag in der Geräteliste.
    pub fn sync_setup(&mut self, device_name: &str, install_id: &str) -> Result<crate::sync::Identity, VaultError> {
        let me = match self.sync_identity(install_id) {
            Some(i) => i,
            None => { let i = crate::sync::Identity::generate(device_name, install_id); self.set_meta_text(KEY_SYNC_LOCAL, Some(i.to_json())); i }
        };
        if self.sync_group().is_none() { self.set_meta_text(KEY_SYNC_GROUP, Some(crate::sync::Group::generate().to_json())); }
        let mut m = self.sync_members();
        if !m.iter().any(|x| x.id == me.device_id) { m.push(me.as_member()); self.set_sync_members(&m); }
        self.save_if_dirty()?;
        Ok(me)
    }

    /// Nach einer Kopplung als neues Gerät: eigene Daten eintragen.
    pub fn sync_store_joined(&mut self, me: &crate::sync::Identity, group: &crate::sync::Group, members: &[crate::sync::Member]) -> Result<(), VaultError> {
        self.set_meta_text(KEY_SYNC_LOCAL, Some(me.to_json()));
        self.set_meta_text(KEY_SYNC_GROUP, Some(group.to_json()));
        let mut m = crate::sync::members_from_json(Some(&union_devices(self.meta_text(KEY_SYNC_DEVICES).as_deref(), Some(&crate::sync::members_to_json(members))).unwrap_or_default()));
        if !m.iter().any(|x| x.id == me.device_id) { m.push(me.as_member()); }
        self.set_sync_members(&m);
        self.save()
    }

    /// Stand für die Netzwerkfäden; None, wenn der Abgleich nicht eingerichtet ist.
    pub fn sync_snapshot(&self, install_id: &str) -> Option<crate::sync::Snapshot> {
        let (me, group) = (self.sync_identity(install_id)?, self.sync_group()?);
        let transfer = self.transfer().ok()?;
        Some(crate::sync::Snapshot { group, me, members: self.sync_members(), vault_name: self.name(), fingerprint: self.fingerprint(), transfer: std::sync::Arc::new(transfer) })
    }

    /// Inhaltlicher Fingerabdruck (ohne lokale Daten): gleich, wenn zwei Geräte denselben Stand haben.
    pub fn fingerprint(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for l in self.fingerprint_lines() { let _ = writeln!(s, "{l}"); }
        crate::sync::digest_hex(s.as_bytes())
    }

    pub fn fingerprint_lines(&self) -> Vec<String> {
        let t = |x: Option<NaiveDateTime>| x.map(|d| d.and_utc().timestamp()).unwrap_or(0);
        let mut lines: Vec<String> = vec![];
        // Wurzel und Papierkorb zählen nur als Rolle: getrennt angelegte, gekoppelte Tresore haben dafür verschiedene Kennungen.
        let (root, bin) = (self.db.root().id(), self.db.meta.recyclebin_uuid.map(GroupId::from_uuid));
        let rolle = |g: GroupId| if g == root { "R".to_string() } else if Some(g) == bin { "B".to_string() } else { g.uuid().to_string() };
        for e in self.db.iter_all_entries() {
            // Verlauf zählt nicht: die KeePass-Zusammenführung legt ihn je nach Richtung unterschiedlich an.
            lines.push(format!("e{}|{}|{}|{}", e.id().uuid(), t(e.times.last_modification), t(e.times.location_changed), rolle(e.parent().id())));
        }
        for g in self.db.iter_all_groups() {
            if g.id() == root || Some(g.id()) == bin { continue; }
            let p = g.parent().map(|p| rolle(p.id())).unwrap_or_default();
            lines.push(format!("g{}|{}|{}|{}|{}", g.id().uuid(), g.name, t(g.times.last_modification), t(g.times.location_changed), p));
        }
        for u in self.db.deleted_objects.keys() { lines.push(format!("d{u}")); }
        for (k, v) in &self.db.meta.custom_data {
            if k.starts_with(SYNC_LOCAL_PREFIX) { continue; }
            lines.push(format!("m{k}={}", cd_text(v.value.as_ref()).unwrap_or_default()));
        }
        // Name nur mit Änderungszeitpunkt: getrennt angelegte, gekoppelte Tresore behalten ihren Namen (KeePass gleicht
        // ihn ohne Zeitpunkt nie an); eine Umbenennung hat einen Zeitpunkt und wird übertragen.
        if let Some(c) = self.db.meta.database_name_changed {
            lines.push(format!("n{}|{}", self.db.meta.database_name.clone().unwrap_or_default(), t(Some(c))));
        }
        lines.sort();
        lines
    }
}

/// Text einer abgefangenen Panik.
pub fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| crate::i18n::t("errUnknown"))
}

/// Fremde Wurzel- und Papierkorbgruppe in `other` auf die Kennungen von `me` umhängen. Rückgabe: Kennungen der
/// fremden Gruppen, die beim Zusammenführen nicht übernommen werden dürfen (vorübergehend als gelöscht führen).
fn rebase(other: &mut Database, me: &Database) -> Vec<GroupId> {
    let mut skip = vec![];
    let (my_root, their_root) = (me.root().id(), other.root().id());
    if my_root != their_root && other.group(my_root).is_none() {
        let mine = me.root();
        if let Ok(mut g) = other.root_mut().add_group_with_id(my_root) {
            g.name = mine.name.clone();
            g.times = mine.times.clone();
            g.notes = mine.notes.clone();
        }
        let (entries, groups): (Vec<EntryId>, Vec<GroupId>) = {
            let r = other.root();
            (r.entry_ids().collect(), r.group_ids().filter(|g| *g != my_root).collect())
        };
        for e in entries { if let Some(mut x) = other.entry_mut(e) { let _ = x.move_to(my_root); } }
        for k in groups { if let Some(mut x) = other.group_mut(k) { let _ = x.move_to(my_root); } }
        skip.push(their_root);
    }
    if let (Some(mb), Some(tb)) = (me.meta.recyclebin_uuid, other.meta.recyclebin_uuid) {
        let (mb, tb) = (GroupId::from_uuid(mb), GroupId::from_uuid(tb));
        let parent = me.group(mb).and_then(|g| g.parent().map(|p| p.id()));
        if mb != tb && other.group(tb).is_some() && other.group(mb).is_none() {
            if let (Some(p), Some(mine)) = (parent.filter(|p| other.group(*p).is_some()), me.group(mb)) {
                let ok = match other.group_mut(p) {
                    Some(mut pg) => match pg.add_group_with_id(mb) {
                        Ok(mut g) => { g.name = mine.name.clone(); g.times = mine.times.clone(); true }
                        Err(_) => false,
                    },
                    None => false,
                };
                if ok {
                    let (entries, groups): (Vec<EntryId>, Vec<GroupId>) = {
                        let b = other.group(tb).expect("Papierkorb");
                        (b.entry_ids().collect(), b.group_ids().collect())
                    };
                    for e in entries { if let Some(mut x) = other.entry_mut(e) { let _ = x.move_to(mb); } }
                    for k in groups { if let Some(mut x) = other.group_mut(k) { let _ = x.move_to(mb); } }
                    other.meta.recyclebin_uuid = Some(mb.uuid());
                    skip.push(tb);
                }
            }
        }
    }
    skip
}

pub const SYNC_LOCAL_PREFIX: &str = "cardfold.sync.local";
pub const KEY_SYNC_LOCAL: &str = "cardfold.sync.local";
pub const KEY_SYNC_GROUP: &str = "cardfold.sync.group";
pub const KEY_SYNC_DEVICES: &str = "cardfold.sync.devices";

/// Vereinigung zweier Gerätelisten (JSON-Arrays) über die Gerätekennung; das spätere Hinzufügen oder Entfernen gilt.
fn union_devices(a: Option<&str>, b: Option<&str>) -> Option<String> {
    let parse = |s: Option<&str>| -> Vec<serde_json::Value> { s.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default() };
    let (la, lb) = (parse(a), parse(b));
    if la.is_empty() && lb.is_empty() { return None; }
    let mut out: Vec<serde_json::Value> = la;
    for d in lb {
        let id = d["id"].as_str().unwrap_or_default().to_string();
        match out.iter_mut().find(|x| x["id"].as_str() == Some(id.as_str())) {
            Some(x) => {
                // Jeweils den späteren Zeitpunkt: Hinzufügen und Entfernen; aktiv ist, was zuletzt geschah.
                if d["removed"].as_i64() > x["removed"].as_i64() { x["removed"] = d["removed"].clone(); }
                if d["added"].as_i64() > x["added"].as_i64() { x["added"] = d["added"].clone(); x["public"] = d["public"].clone(); }
                if d["renamed"].as_i64().unwrap_or(0) > x["renamed"].as_i64().unwrap_or(0) { x["name"] = d["name"].clone(); x["renamed"] = d["renamed"].clone(); }
            }
            None => out.push(d),
        }
    }
    out.sort_by(|x, y| x["id"].as_str().cmp(&y["id"].as_str()));
    Some(serde_json::Value::Array(out).to_string())
}

// ---- Sicherungen (wie backup_service.dart) -------------------------------------------

pub const BACKUP_FOLDER: &str = "Cardfold-Sicherungen";

pub fn secondary_backup_dir() -> &'static std::sync::Mutex<Option<String>> {
    static D: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    &D
}

pub fn backup_dir_for(vault: &Path, base: Option<&Path>) -> PathBuf {
    let base = base.map(Path::to_path_buf).unwrap_or_else(|| vault.parent().unwrap_or(Path::new(".")).to_path_buf());
    base.join(BACKUP_FOLDER).join(vault.file_stem().unwrap_or_default())
}

fn stamp() -> String { Local::now().format("%Y-%m-%d_%H-%M-%S-%3f").to_string() }

fn parse_stamp(name: &str) -> Option<NaiveDateTime> {
    let base = name.strip_suffix(".kdbx")?;
    let core = &base[..base.len().min(23)];
    NaiveDateTime::parse_from_str(core, "%Y-%m-%d_%H-%M-%S-%3f").ok()
}

fn copy_into(src: &Path, dir: &Path, st: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut target = dir.join(format!("{st}.kdbx"));
    let mut n = 1;
    while target.exists() { target = dir.join(format!("{st}-{n}.kdbx")); n += 1; }
    let tmp = target.with_extension("kdbx.tmp");
    std::fs::copy(src, &tmp)?;
    std::fs::rename(&tmp, &target)
}

/// 10 neueste behalten, dazu je Monat eine für 12 Monate.
fn prune(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(NaiveDateTime, PathBuf)> = rd.flatten().filter_map(|e| parse_stamp(&e.file_name().to_string_lossy()).map(|t| (t, e.path()))).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let now = Local::now().naive_local();
    let oldest = (now.year() * 12 + now.month() as i32 - 1) - 11;
    let mut months = HashSet::new();
    for (i, (t, p)) in files.iter().enumerate() {
        let m = t.year() * 12 + t.month() as i32 - 1;
        let keep = i < 10 || (m >= oldest && months.insert(m));
        if !keep { let _ = std::fs::remove_file(p); }
    }
}

/// Kopie der bisherigen Datei vor dem Überschreiben; Rückgabe: Problem mit der lokalen Sicherung.
/// Der zweite Sicherungsort (oft ein Netzlaufwerk) wird im Hintergrund beschrieben, damit Speichern nie hängt.
/// Wird nach jedem erfolgreichen Speichern mit dem Pfad der Tresordatei aufgerufen (Android: an den
/// gewählten Speicherort hochladen). Die PC-Fassung setzt nichts.
pub static NACH_SPEICHERN: std::sync::OnceLock<fn(&Path)> = std::sync::OnceLock::new();

fn backup_before_save(vault: &Path) -> Option<String> {
    if !vault.exists() { return None; }
    let st = stamp();
    let mut issue = None;
    let d = backup_dir_for(vault, None);
    if let Err(e) = copy_into(vault, &d, &st) { issue = Some(crate::i18n::tf("errBackupFailed", &[("error", &e.to_string())])); } else { prune(&d); }
    let second = secondary_backup_dir().lock().unwrap().clone();
    if let Some(s) = second.filter(|s| !s.trim().is_empty()) {
        // Den alten Stand jetzt lesen (lokal, schnell); geschrieben wird er im Hintergrund.
        match std::fs::read(vault) {
            Ok(bytes) => second_queue(SecondJob { vault: vault.to_path_buf(), base: PathBuf::from(s), stamp: st, bytes }),
            Err(e) => issue = Some(crate::i18n::tf("errBackupSecondFailed", &[("error", &e.to_string())])),
        }
    }
    issue
}

struct SecondJob { vault: PathBuf, base: PathBuf, stamp: String, bytes: Vec<u8> }

static SECOND_PENDING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SECOND_ISSUE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn second_queue(job: SecondJob) {
    use std::sync::{mpsc, OnceLock, Mutex};
    static TX: OnceLock<Mutex<mpsc::Sender<SecondJob>>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<SecondJob>();
        std::thread::Builder::new().name("zweite-sicherung".into()).spawn(move || {
            for j in rx {
                let r = second_write(&j);
                *SECOND_ISSUE.lock().unwrap() = r.err();
                SECOND_PENDING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }).expect("Sicherungs-Thread");
        Mutex::new(tx)
    });
    SECOND_PENDING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if tx.lock().unwrap().send(job).is_err() { SECOND_PENDING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); }
}

fn second_write(j: &SecondJob) -> Result<(), String> {
    if !j.base.is_dir() { return Err(crate::i18n::tf("errBackupSecondUnreachable", &[("path", &j.base.display().to_string())])); }
    let dir = backup_dir_for(&j.vault, Some(&j.base));
    let res = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let mut target = dir.join(format!("{}.kdbx", j.stamp));
        let mut n = 1;
        while target.exists() { target = dir.join(format!("{}-{n}.kdbx", j.stamp)); n += 1; }
        let tmp = target.with_extension("kdbx.tmp");
        std::fs::write(&tmp, &j.bytes)?;
        std::fs::rename(&tmp, &target)
    })();
    res.map_err(|e| crate::i18n::tf("errBackupSecondFailed", &[("error", &e.to_string())]))?;
    prune(&dir);
    Ok(())
}

/// Wie viele Sicherungen am zweiten Ort noch geschrieben werden.
pub fn second_pending() -> usize { SECOND_PENDING.load(std::sync::atomic::Ordering::SeqCst) }

/// Letztes Problem am zweiten Sicherungsort (einmalig abholen).
pub fn take_second_issue() -> Option<String> { SECOND_ISSUE.lock().unwrap().take() }

#[cfg(test)]
mod hist_tests {
    use super::*;
    use keepass::db::{AutoType, DataTransferObfuscation};

    fn base() -> Database {
        let mut db = Database::with_config(DatabaseConfig::default());
        let t = NaiveDateTime::parse_from_str("2026-12-10 15:08:27", "%Y-%m-%d %H:%M:%S").unwrap();
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.fields.insert("Title".into(), Value::unprotected("Karte".to_string()));
        e.fields.insert("PIN".into(), Value::protected("1234".to_string()));
        e.times.last_modification = Some(t);
        e.times.creation = Some(t);
        e.history = Some(Default::default());
        drop(root);
        db
    }

    /// Wie KeePassXC denselben Stand speichert: leere Standardfelder, Auto-Type, _LAST_MODIFIED – gleiche Zeit.
    fn as_keepassxc(db: &mut Database) {
        let id = db.iter_all_entries().next().unwrap().id();
        let mut e = db.entry_mut(id).unwrap();
        for k in ["UserName", "URL", "Notes"] { e.fields.insert(k.into(), Value::unprotected(String::new())); }
        e.fields.insert("Password".into(), Value::protected(String::new()));
        e.autotype = Some(AutoType { enabled: true, default_sequence: None, data_transfer_obfuscation: DataTransferObfuscation::None, associations: vec![] });
        e.custom_data.insert("_LAST_MODIFIED".into(), CustomDataItem { value: Some(CustomDataValue::String("Fri Dec 11 17:12:05 2026 GMT".into())), last_modification_time: None });
    }

    fn hist_len(db: &Database) -> usize { db.iter_all_entries().next().unwrap().history.as_ref().map_or(0, |h| h.get_entries().len()) }

    fn rounds(tidy: bool) -> (usize, usize) {
        let mut a = base();
        let mut b = a.clone();
        as_keepassxc(&mut b);
        for _ in 0..12 {
            if tidy { tidy_db(&mut a); tidy_db(&mut b); }
            let bb = b.clone(); a.merge(&bb).unwrap();
            if tidy { tidy_db(&mut a); }
            let aa = a.clone(); b.merge(&aa).unwrap();
            if tidy { tidy_db(&mut b); }
        }
        (hist_len(&a), hist_len(&b))
    }

    /// Abgleich Cardfold ↔ KeePassXC-Schreibweise: ohne Angleichung wächst der Verlauf, mit bleibt er leer.
    #[test]
    fn no_history_growth() {
        let (a, b) = rounds(false);
        println!("ohne Angleichung: Verlauf {a} / {b}");
        let (a, b) = rounds(true);
        assert_eq!((a, b), (0, 0));
    }

    /// Verlauf mit echten Änderungen bleibt erhalten, höchstens 10 Stände.
    #[test]
    fn keeps_real_history() {
        let mut db = base();
        let id = db.iter_all_entries().next().unwrap().id();
        for i in 0..15 {
            let mut e = db.entry_mut(id).unwrap();
            let _ = e.track_changes();
            e.fields.insert("PIN".into(), Value::protected(format!("{i:04}")));
            e.times.last_modification = Some(e.times.last_modification.unwrap() + chrono::Duration::seconds(60));
        }
        assert_eq!(hist_len(&db), 15);
        assert!(tidy_db(&mut db));
        assert_eq!(hist_len(&db), 10);
        let h = db.iter_all_entries().next().unwrap().history.clone().unwrap();
        let t: Vec<_> = h.get_entries().iter().map(|x| x.times.last_modification.unwrap()).collect();
        assert!(t.windows(2).all(|w| w[0] > w[1]), "neueste zuerst");
        assert!(!tidy_db(&mut db));
    }

    /// Aufgeblähten Tresor eines Handys aufräumen (CARDFOLD_HIST=<kdbx>, Passwort test1234; arbeitet auf einer Kopie).
    #[test]
    fn repair_bloated() {
        let Ok(p) = std::env::var("CARDFOLD_HIST") else { return };
        let copy = std::path::PathBuf::from(format!("{p}.repariert.kdbx"));
        std::fs::copy(&p, &copy).unwrap();
        let before = std::fs::metadata(&copy).unwrap().len();
        let v = Vault::open(&copy, "test1234").unwrap();
        let max = v.db.iter_all_entries().map(|e| e.history.as_ref().map_or(0, |h| h.get_entries().len())).max().unwrap();
        let after = std::fs::metadata(&copy).unwrap().len();
        println!("Größe {before} → {after} Bytes, längster Verlauf {max}");
        assert!(max <= 10);
    }
}

#[cfg(test)]
mod hist_diag {
    use super::*;
    /// Echter Handytresor nach 6 Abgleichrunden (CARDFOLD_HIST2=<kdbx>): danach je Zeitpunkt nur ein Stand.
    #[test]
    fn one_version_per_time() {
        let Ok(p) = std::env::var("CARDFOLD_HIST2") else { return };
        let mut db = Database::open(&mut std::fs::File::open(&p).unwrap(), DatabaseKey::new().with_password("test1234")).unwrap();
        tidy_db(&mut db);
        for e in db.iter_all_entries() {
            let Some(h) = e.history.as_ref() else { continue };
            let t: Vec<_> = h.get_entries().iter().map(|x| x.times.last_modification).collect();
            let mut u = t.clone(); u.dedup();
            println!("{:?}: {} Stände", e.fields.get("Title").map(|v| v.to_string()), t.len());
            assert_eq!(t.len(), u.len(), "doppelte Zeitpunkte bei {:?}", e.fields.get("Title").map(|v| v.to_string()));
        }
    }
}

#[cfg(test)]
mod hist_diag2 {
    use super::*;
    fn dups(db: &Database) -> usize {
        db.iter_all_entries().map(|e| {
            let h = e.history.as_ref().map(|h| h.get_entries().clone()).unwrap_or_default();
            let mut n = 0;
            for i in 0..h.len() { for j in i + 1..h.len() { if same_version(&h[i], &h[j]) { n += 1; } } }
            n
        }).sum()
    }
    #[test]
    fn binary_vs_text_favorite() {
        let mut db = Database::with_config(DatabaseConfig::default());
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.fields.insert("Title".into(), Value::unprotected("X".to_string()));
        let (mut a, mut b) = ((*e).clone(), (*e).clone());
        drop(e); drop(root);
        a.custom_data.insert(KEY_FAV.into(), CustomDataItem { value: Some(CustomDataValue::String("true".into())), last_modification_time: None });
        b.custom_data.insert(KEY_FAV.into(), CustomDataItem { value: Some(CustomDataValue::Binary(vec![182, 187, 158])), last_modification_time: None });
        assert!(!same_version(&a, &b));
        canon_entry(&mut a); canon_entry(&mut b);
        assert!(same_version(&a, &b));
    }
    /// Ablauf wie auf den Handys: Favorit/Text über upsert ändern, Datei speichern, Bytes beim anderen Gerät einmischen.
    #[test]
    fn phone_like_rounds() {
        let dir = std::env::temp_dir().join(format!("cf-phone-rounds-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let (ap, bp) = (dir.join("a.kdbx"), dir.join("b.kdbx"));
        let mut a = Vault::create(&ap, "pw", "T").unwrap();
        let mut c = a.new_entry("credit_card");
        c.title = "Discover".into();
        a.upsert(&c).unwrap();
        std::fs::copy(&ap, &bp).unwrap();
        let mut b = Vault::open(&bp, "pw").unwrap();
        for r in 0..12 {
            let (src, dst, sp) = if r % 2 == 0 { (&mut a, &mut b, &ap) } else { (&mut b, &mut a, &bp) };
            let (live, _) = src.entries();
            let mut e = live.into_iter().find(|e| e.title == "Discover").unwrap();
            e.favorite = !e.favorite;
            if r % 3 == 0 { e.values.insert("Product".into(), format!("P{r}")); }
            src.upsert(&e).unwrap();
            let bytes = std::fs::read(sp).unwrap();
            dst.merge_transfer(&bytes, "pw").unwrap();
            for v in [&*src, &*dst] { assert_eq!(dups(&v.db), 0, "Runde {r}"); }
        }
        let fa = Database::open(&mut std::fs::File::open(&ap).unwrap(), DatabaseKey::new().with_password("pw")).unwrap();
        let n = fa.iter_all_entries().map(|e| e.history.as_ref().map_or(0, |h| h.get_entries().len())).max().unwrap();
        assert!(n <= 10, "Verlauf {n}");
        assert_eq!(dups(&fa), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Echte Handydateien: Redmi öffnen (räumt auf), Wiko-Stand hineinmischen, dann zurück.
    #[test]
    fn merge_real_files() {
        let (Ok(r), Ok(w)) = (std::env::var("CARDFOLD_R"), std::env::var("CARDFOLD_W")) else { return };
        let dir = std::env::temp_dir().join("cf-merge-test");
        let _ = std::fs::create_dir_all(&dir);
        let (rp, wp) = (dir.join("r.kdbx"), dir.join("w.kdbx"));
        std::fs::copy(&r, &rp).unwrap(); std::fs::copy(&w, &wp).unwrap();
        let raw = Database::open(&mut std::fs::File::open(&rp).unwrap(), DatabaseKey::new().with_password("test1234")).unwrap();
        println!("Redmi roh: {} doppelte", dups(&raw));
        for e in raw.iter_all_entries() {
            let Some(h) = e.history.as_ref() else { continue };
            if h.get_entries().len() < 10 { continue; }
            println!("aktuell {:?} fav={:?}", e.times.last_modification, e.custom_data.get("cardfold.favorite").map(|c| format!("{:?}", c.value)));
            for (i, x) in h.get_entries().iter().enumerate() {
                println!("  [{i}] {:?} fav={:?} prod={:?} bank={:?}", x.times.last_modification, x.custom_data.get("cardfold.favorite").map(|c| format!("{:?}", c.value)), x.get("Product"), x.get("Bank"));
            }
        }
        let mut rv = Vault::open(&rp, "test1234").unwrap();
        println!("Redmi nach Öffnen: {} doppelte", dups(&rv.db));
        let mut wv = Vault::open(&wp, "test1234").unwrap();
        for runde in 0..3 {
            let wb = std::fs::read(&wp).unwrap();
            rv.merge_transfer(&wb, "test1234").unwrap();
            let rb = std::fs::read(&rp).unwrap();
            wv.merge_transfer(&rb, "test1234").unwrap();
            let rd = Database::open(&mut std::fs::File::open(&rp).unwrap(), DatabaseKey::new().with_password("test1234")).unwrap();
            println!("Runde {runde}: Redmi-Datei {} doppelte, Speicher {}, Wiko {}", dups(&rd), dups(&rv.db), dups(&wv.db));
        }
    }
}

#[cfg(test)]
mod debit_tests {
    use super::*;

    /// Debitkarten (alter Typ „debit_card“) gehen beim Öffnen verlustfrei in der Bankkarte auf.
    #[test]
    fn debit_merges_into_bank_card() {
        let dir = std::env::temp_dir().join(format!("cf-debit-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("t.kdbx");
        let mut v = Vault::create(&p, "pw", "T").unwrap();
        // Eigene Fassung des Debittyps mit einem Feld, das die Bankkarte nicht kennt
        let mut own = builtin_type("credit_card").unwrap().clone();
        own.id = OLD_DEBIT_TYPE.into();
        own.fields.push(FieldDef { custom_label: Some("Filiale".into()), ..FieldDef::custom("Branch", "text") });
        v.save_type(own).unwrap();
        // Drei alte Einträge direkt in der Datei, wie ältere Fassungen sie schrieben
        let root = v.db.root().id();
        let add = |v: &mut Vault, title: &str, kind: Option<&str>, extra: &[(&str, &str, bool)]| {
            let mut g = v.db.group_mut(root).unwrap();
            let mut e = g.add_entry();
            e.fields.insert("Title".into(), Value::unprotected(title.to_string()));
            e.fields.insert(F_TYPE.into(), Value::unprotected(OLD_DEBIT_TYPE.to_string()));
            e.fields.insert("Card Number".into(), Value::unprotected("4000056655665556".to_string()));
            e.fields.insert("Cardholder".into(), Value::unprotected("ERIKA MUSTERFRAU".to_string()));
            if let Some(k) = kind { e.fields.insert("Card Kind".into(), Value::unprotected(k.to_string())); }
            for (k, val, prot) in extra {
                e.fields.insert(k.to_string(), if *prot { Value::protected(val.to_string()) } else { Value::unprotected(val.to_string()) });
            }
        };
        add(&mut v, "Giro", None, &[("PIN", "1234", true), ("Initial PIN", "9999", true), ("Branch", "Mitte", false)]);
        add(&mut v, "Prepaid", Some("prepaid"), &[]);
        add(&mut v, "Leer", Some(""), &[]);
        v.save().unwrap();
        // Lesen ohne Umstellung (wie im Leser): schon als Bankkarte mit Kartenart
        {
            let bytes = std::fs::read(&p).unwrap();
            let mut ro = Vault::open_bytes_readonly("t", &bytes, "pw", None).unwrap();
            let (live, _) = ro.entries();
            assert!(live.iter().all(|e| e.type_id == "credit_card"));
            assert_eq!(live.iter().find(|e| e.title == "Giro").unwrap().get("Card Kind"), Some("debit"));
            assert!(ro.types().iter().all(|t| t.id != OLD_DEBIT_TYPE), "Debittyp noch in der Typenliste");
        }
        drop(v);
        // Öffnen stellt um und speichert
        let mut v = Vault::open(&p, "pw").unwrap();
        fn titled(e: &keepass::db::Entry, t: &str) -> bool { e.fields.get("Title").is_some_and(|x| { let s: &str = x.get(); s == t }) }
        let raw = |v: &Vault, title: &str, k: &str| v.db.iter_all_entries().find(|e| titled(e, title))
            .and_then(|e| e.fields.get(k).map(|x| { let s: &str = x.get(); s.to_string() }));
        assert_eq!(raw(&v, "Giro", F_TYPE).as_deref(), Some("credit_card"));
        assert_eq!(raw(&v, "Giro", "Card Kind").as_deref(), Some("debit"));
        assert_eq!(raw(&v, "Prepaid", "Card Kind").as_deref(), Some("prepaid"), "eingetragene Kartenart bleibt");
        assert_eq!(raw(&v, "Leer", "Card Kind").as_deref(), Some("debit"));
        // Nichts geht verloren, Geheimes bleibt geschützt
        assert_eq!(raw(&v, "Giro", "PIN").as_deref(), Some("1234"));
        assert_eq!(raw(&v, "Giro", "Initial PIN").as_deref(), Some("9999"));
        assert_eq!(raw(&v, "Giro", "Branch").as_deref(), Some("Mitte"));
        assert!(v.db.iter_all_entries().find(|e| titled(e, "Giro")).unwrap().fields.get("Initial PIN").unwrap().is_protected());
        let (live, _) = v.entries();
        let giro = live.iter().find(|e| e.title == "Giro").unwrap();
        let extra = parse_extra_fields(giro.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        assert_eq!(extra.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["Branch"], "Feld der eigenen Debitfassung wird Zusatzfeld");
        assert_eq!(extra[0].custom_label.as_deref(), Some("Filiale"));
        // Frühere Felder erscheinen mit Bezeichnung und verdeckt
        let f = orphan_field("Initial PIN");
        assert!(f.protected && f.label_key.as_deref() == Some("field_initialPin"));
        assert!(!v.has_type_override(OLD_DEBIT_TYPE), "eigene Debitfassung entfällt");
        assert!(!v.merge_debit_cards(), "zweites Öffnen ändert nichts mehr");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Zwei-Faktor-Felder: KeePass-2-Felder bleiben beim Bearbeiten unverändert, ein neues „otp“ wird geschützt gespeichert.
    #[test]
    fn zwei_faktor_felder() {
        let dir = std::env::temp_dir().join(format!("cf-otp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("t.kdbx");
        let mut v = Vault::create(&p, "pw", "T").unwrap();
        let root = v.db.root().id();
        {
            let mut g = v.db.group_mut(root).unwrap();
            let mut e = g.add_entry();
            e.fields.insert("Title".into(), Value::unprotected("KeePass".to_string()));
            e.fields.insert("TimeOtp-Secret-Base32".into(), Value::protected("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".to_string()));
            e.fields.insert("TimeOtp-Length".into(), Value::unprotected("8".to_string()));
        }
        v.save().unwrap();
        drop(v);
        let mut v = Vault::open(&p, "pw").unwrap();
        let (live, _) = v.entries();
        let mut e = live.iter().find(|e| e.title == "KeePass").unwrap().clone();
        e.title = "KeePass geändert".into();
        v.upsert(&e).unwrap();
        let mut n = v.new_entry("login");
        n.title = "Neu".into();
        n.set("otp", "otpauth://totp/Neu?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Neu");
        v.upsert(&n).unwrap();
        fn titled(e: &keepass::db::Entry, t: &str) -> bool { e.fields.get("Title").is_some_and(|x| { let s: &str = x.get(); s == t }) }
        let feld = |t: &str, k: &str| v.db.iter_all_entries().find(|e| titled(e, t)).and_then(|e| e.fields.get(k).map(|x| { let s: &str = x.get(); (s.to_string(), x.is_protected()) }));
        assert_eq!(feld("KeePass geändert", "TimeOtp-Secret-Base32"), Some(("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(), true)));
        assert_eq!(feld("KeePass geändert", "TimeOtp-Length"), Some(("8".into(), false)));
        assert_eq!(feld("Neu", "otp").map(|x| x.1), Some(true), "neues Geheimnis nicht geschützt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Tresor eines KeePass-/KeePassXC-Umsteigers: alles, was Cardfold nicht selbst nutzt, bleibt beim Ändern und Speichern erhalten.
#[cfg(test)]
mod keepass_erhalt_tests {
    use super::*;
    use keepass::db::{AutoType, AutoTypeAssociation, Color, DataTransferObfuscation};

    const PEM: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgMusterMuster\n-----END PRIVATE KEY-----";
    const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 13, 10, 26, 10];

    fn s(e: &keepass::db::Entry, k: &str) -> Option<(String, bool)> { e.fields.get(k).map(|v| { let x: &str = v.get(); (x.to_string(), v.is_protected()) }) }

    /// Von Hand gebaute KDBX wie aus KeePassXC: Farben, abweichende URL, Auto-Type, eigenes Symbol, Tags, CustomData,
    /// fremde geschützte und ungeschützte Felder (auch leer), Anhang, Passkey, Feldverweis.
    fn umsteiger(path: &Path) {
        let mut db = Database::with_config(DatabaseConfig::default());
        db.meta.database_name = Some("Umstieg".into());
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.fields.insert("Title".into(), Value::unprotected("Sparkasse".to_string()));
        e.fields.insert("UserName".into(), Value::unprotected("erika.musterfrau".to_string()));
        e.fields.insert("Password".into(), Value::protected("Geheim-123".to_string()));
        e.fields.insert("URL".into(), Value::unprotected("https://bank.example".to_string()));
        e.fields.insert("Notes".into(), Value::unprotected("Notiz".to_string()));
        e.fields.insert("Kundennummer".into(), Value::unprotected("K-4711".to_string()));
        e.fields.insert("Online-PIN".into(), Value::protected("2468".to_string()));
        e.fields.insert("Leer".into(), Value::unprotected(String::new()));
        e.foreground_color = Some(Color { r: 0xCC, g: 0, b: 0 });
        e.background_color = Some(Color { r: 0xFF, g: 0xFF, b: 0xCC });
        e.override_url = Some("cmd://firefox {URL}".into());
        e.quality_check = false;
        e.autotype = Some(AutoType { enabled: true, default_sequence: Some("{USERNAME}{TAB}{TAB}{PASSWORD}{ENTER}".into()),
            data_transfer_obfuscation: DataTransferObfuscation::None,
            associations: vec![AutoTypeAssociation { window: "Sparkasse*".into(), sequence: "{PASSWORD}{ENTER}".into() }] });
        e.tags = vec!["Bank".into(), "Privat".into()];
        e.custom_data.insert("KPXC_DECRYPTION_KEY".into(), CustomDataItem { value: Some(CustomDataValue::String("x".into())), last_modification_time: None });
        e.set_icon_custom_new(PNG.to_vec());
        e.add_attachment("vertrag.txt", Value::unprotected(b"Vertragstext".to_vec()));
        let a_id = e.id();
        drop(e);
        let mut p = root.add_entry();
        p.fields.insert("Title".into(), Value::unprotected("Beispiel-Shop".to_string()));
        p.fields.insert("UserName".into(), Value::unprotected("erika".to_string()));
        p.fields.insert("KPEX_PASSKEY_USERNAME".into(), Value::unprotected("erika".to_string()));
        p.fields.insert("KPEX_PASSKEY_RELYING_PARTY".into(), Value::unprotected("shop.example".to_string()));
        p.fields.insert("KPEX_PASSKEY_CREDENTIAL_ID".into(), Value::unprotected("Y3JlZA".to_string()));
        p.fields.insert("KPEX_PASSKEY_USER_HANDLE".into(), Value::protected("aGFuZGxl".to_string()));
        p.fields.insert("KPEX_PASSKEY_PRIVATE_KEY_PEM".into(), Value::protected(PEM.to_string()));
        p.tags = vec!["Passkey".into()];
        drop(p);
        let mut r = root.add_entry();
        let hex = a_id.uuid().simple().to_string().to_uppercase();
        r.fields.insert("Title".into(), Value::unprotected("Sparkasse Zweitzugang".to_string()));
        r.fields.insert("UserName".into(), Value::unprotected(format!("{{REF:U@I:{hex}}}")));
        r.fields.insert("Password".into(), Value::protected("{REF:P@T:Sparkasse}".to_string()));
        drop(r);
        drop(root);
        let mut bytes = vec![];
        db.save(&mut bytes, DatabaseKey::new().with_password("pw")).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn umsteiger_tresor_bleibt_vollstaendig() {
        let dir = std::env::temp_dir().join(format!("cf-umstieg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("umstieg.kdbx");
        umsteiger(&path);

        let mut v = Vault::open(&path, "pw").unwrap();
        let (live, _) = v.entries();
        let a = live.iter().find(|e| e.title == "Sparkasse").unwrap().clone();
        // fremde Felder sind da, geschützte als geschützt erkannt
        assert_eq!(a.get("Kundennummer"), Some("K-4711"));
        assert!(a.protected.contains("Online-PIN") && !a.protected.contains("Kundennummer"));
        assert!(orphan_field_of("Online-PIN", a.protected.contains("Online-PIN")).protected);
        assert_eq!(a.tags, vec!["Bank".to_string(), "Privat".to_string()]);
        // Passkey erkannt, Verweis aufgelöst
        let p = live.iter().find(|e| e.title == "Beispiel-Shop").unwrap().clone();
        assert_eq!(crate::verweise::passkey(&p), Some(("shop.example".into(), "erika".into())));
        let r = live.iter().find(|e| e.title == "Sparkasse Zweitzugang").unwrap().clone();
        assert_eq!(crate::verweise::feld(&live, &r, "UserName"), "erika.musterfrau");
        assert_eq!(crate::verweise::feld(&live, &r, "Password"), "Geheim-123");

        // ändern und speichern (wie der Editor: ganzer Eintrag zurück)
        let mut a2 = a.clone();
        a2.set("UserName", "erika.neu");
        a2.set("Notes", "geänderte Notiz");
        v.upsert(&a2).unwrap();
        let mut p2 = p.clone();
        p2.title = "Beispiel-Shop (Passkey)".into();
        v.upsert(&p2).unwrap();
        let mut r2 = r.clone();
        r2.set("Notes", "Zweitzugang");
        v.upsert(&r2).unwrap();
        drop(v);

        // wieder laden, direkt mit der KeePass-Bibliothek: alles da
        let db = Database::open(&mut std::fs::File::open(&path).unwrap(), DatabaseKey::new().with_password("pw")).unwrap();
        let find = |t: &str| db.iter_all_entries().find(|e| s(e, "Title").is_some_and(|x| x.0 == t)).unwrap();
        let e = find("Sparkasse");
        assert_eq!(s(&e, "UserName"), Some(("erika.neu".into(), false)));
        assert_eq!(s(&e, "Password"), Some(("Geheim-123".into(), true)));
        assert_eq!(s(&e, "Notes").unwrap().0, "geänderte Notiz");
        assert_eq!(s(&e, "Kundennummer"), Some(("K-4711".into(), false)));
        assert_eq!(s(&e, "Online-PIN"), Some(("2468".into(), true)));
        assert_eq!(s(&e, "Leer"), Some((String::new(), false)), "leeres Zusatzfeld bleibt");
        assert_eq!(e.foreground_color, Some(Color { r: 0xCC, g: 0, b: 0 }));
        assert_eq!(e.background_color, Some(Color { r: 0xFF, g: 0xFF, b: 0xCC }));
        assert_eq!(e.override_url.as_deref(), Some("cmd://firefox {URL}"));
        assert!(!e.quality_check);
        let at = e.autotype.as_ref().unwrap();
        assert_eq!(at.default_sequence.as_deref(), Some("{USERNAME}{TAB}{TAB}{PASSWORD}{ENTER}"));
        assert_eq!(at.associations.len(), 1);
        assert_eq!(at.associations[0].window, "Sparkasse*");
        assert_eq!(e.tags, vec!["Bank".to_string(), "Privat".to_string()]);
        assert!(e.custom_data.contains_key("KPXC_DECRYPTION_KEY"));
        assert_eq!(e.custom_icon().map(|c| c.data.clone()), Some(PNG.to_vec()));
        assert_eq!(e.attachments_named().map(|(n, _)| n.to_string()).collect::<Vec<_>>(), vec!["vertrag.txt".to_string()]);
        assert!(!e.fields.contains_key(F_DESIGN));

        let p = find("Beispiel-Shop (Passkey)");
        assert_eq!(s(&p, "KPEX_PASSKEY_PRIVATE_KEY_PEM"), Some((PEM.into(), true)), "privater Schlüssel unverändert und geschützt");
        assert_eq!(s(&p, "KPEX_PASSKEY_USER_HANDLE"), Some(("aGFuZGxl".into(), true)));
        assert_eq!(s(&p, "KPEX_PASSKEY_RELYING_PARTY").unwrap().0, "shop.example");
        assert_eq!(s(&p, "KPEX_PASSKEY_CREDENTIAL_ID").unwrap().0, "Y3JlZA");
        assert_eq!(p.tags, vec!["Passkey".to_string()]);

        let r = find("Sparkasse Zweitzugang");
        assert!(s(&r, "UserName").unwrap().0.starts_with("{REF:U@I:"), "Rohtext des Verweises bleibt gespeichert");
        assert_eq!(s(&r, "Password"), Some(("{REF:P@T:Sparkasse}".into(), true)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod kopplung_tests {
    use super::*;

    fn tresor(dir: &Path, name: &str, karte: &str, ordner: &str, weg: &str) -> Vault {
        let mut v = Vault::create(&dir.join(format!("{name}.kdbx")), "pw", name).unwrap();
        let f = v.create_folder(ordner, "", "", None).unwrap();
        let mut e = v.new_entry("credit_card");
        e.title = karte.into();
        e.folder = f;
        v.upsert(&e).unwrap();
        let mut d = v.new_entry("login");
        d.title = weg.into();
        v.upsert(&d).unwrap();
        v.move_to_trash(&d.uuid).unwrap();
        v
    }

    fn titel(v: &mut Vault) -> (Vec<String>, Vec<String>) {
        let (live, bin) = v.entries();
        let mut a: Vec<String> = live.into_iter().map(|e| e.title).collect();
        let mut b: Vec<String> = bin.into_iter().map(|e| e.title).collect();
        a.sort(); b.sort();
        (a, b)
    }

    /// Zwei getrennt angelegte Tresore koppeln: früher Panik „cannot re-add root“ (Absturz beider Apps).
    #[test]
    fn getrennte_tresore_zusammenfuehren() {
        let dir = std::env::temp_dir().join(format!("cf-kopplung-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut pc = tresor(&dir, "PC", "Visa PC", "Banken", "Alt PC");
        let mut handy = tresor(&dir, "Handy", "Amex Handy", "Reisen", "Alt Handy");
        assert_ne!(pc.db.root().id(), handy.db.root().id());
        for _ in 0..3 {
            let (b, p) = pc.transfer().unwrap();
            handy.merge_transfer(&b, &p).unwrap();
            let (b, p) = handy.transfer().unwrap();
            pc.merge_transfer(&b, &p).unwrap();
        }
        for v in [&mut pc, &mut handy] {
            let (live, bin) = titel(v);
            assert_eq!(live, vec!["Amex Handy", "Visa PC"]);
            assert_eq!(bin, vec!["Alt Handy", "Alt PC"]);
            let mut f: Vec<String> = v.folders().into_iter().map(|f| f.name).collect();
            f.sort();
            assert_eq!(f, vec!["Banken", "Reisen"], "keine fremde Wurzel und kein zweiter Papierkorb als Ordner");
        }
        let (la, lb) = (pc.fingerprint_lines(), handy.fingerprint_lines());
        for l in la.iter().filter(|l| !lb.contains(l)) { println!("nur PC:    {l}"); }
        for l in lb.iter().filter(|l| !la.contains(l)) { println!("nur Handy: {l}"); }
        assert_eq!(pc.fingerprint(), handy.fingerprint(), "gleicher Stand, sonst gleichen die Geräte endlos ab");
        // Umbenennen auf einem Gerät kommt beim anderen an.
        pc.rename("Gemeinsam").unwrap();
        let (b, p) = pc.transfer().unwrap();
        handy.merge_transfer(&b, &p).unwrap();
        assert_eq!(handy.name(), "Gemeinsam");
        assert_eq!(pc.fingerprint(), handy.fingerprint());
        // Gespeicherte Datei ist wieder lesbar und enthält alles.
        let mut neu = Vault::open(&pc.path.clone(), "pw").unwrap();
        assert_eq!(titel(&mut neu).0.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod speichern_tests {
    use super::*;

    fn ordner() -> PathBuf { let d = std::env::temp_dir().join(format!("cardfold-speichern-{}", uuid::Uuid::new_v4())); std::fs::create_dir_all(&d).unwrap(); d }

    fn mit_eintrag(d: &Path) -> (Vault, Entry) {
        let mut v = Vault::create(&d.join("Probe.kdbx"), "Test-Passwort 123!", "Probe").unwrap();
        let mut e = v.new_entry("login");
        e.title = "Forum".into();
        e.set("UserName", "erika");
        e.set("Password", "alt");
        v.upsert(&e).unwrap();
        let e = v.entries().0.remove(0);
        (v, e)
    }

    /// Zwei Programme mit derselben Datei (zweites Fenster, KeePassXC, OneDrive): Beide Änderungen bleiben.
    #[test]
    fn fremde_aenderung_bleibt() {
        let d = ordner();
        let (mut a, e) = mit_eintrag(&d);
        let mut b = Vault::open(&a.path, "Test-Passwort 123!").unwrap();
        let mut neu = b.new_entry("login");
        neu.title = "Vom anderen Programm".into();
        b.upsert(&neu).unwrap();
        let mut mein = e.clone();
        mein.set("URL", "https://forum.example");
        a.upsert(&mein).unwrap();
        assert!(a.zusammengefuehrt);
        let l = Vault::open(&a.path, "Test-Passwort 123!").unwrap().entries().0;
        assert_eq!(l.len(), 2);
        assert!(l.iter().any(|x| x.get("URL") == Some("https://forum.example")));
        // Ohne fremde Änderung wird nichts gemeldet.
        a.zusammengefuehrt = false;
        a.upsert(&mein).unwrap();
        assert!(!a.zusammengefuehrt);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Hat die Datei inzwischen ein anderes Passwort, wird sie nicht überschrieben; der eigene Stand lässt sich retten.
    #[test]
    fn anderes_passwort_ueberschreibt_nicht() {
        let d = ordner();
        let (mut a, e) = mit_eintrag(&d);
        let mut b = Vault::open(&a.path, "Test-Passwort 123!").unwrap();
        b.change_password("Ganz-Anders-456!").unwrap();
        let vorher = std::fs::read(&a.path).unwrap();
        assert!(a.upsert(&e).is_err());
        assert_eq!(std::fs::read(&a.path).unwrap(), vorher);
        let k = a.rettungskopie().unwrap();
        assert_eq!(Vault::open(&k, "Test-Passwort 123!").unwrap().entries().0.len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Die alte Datei bleibt stehen, bis die neue fertig ist: nie fehlend, nie halb; misslingt es, bleibt sie ganz.
    #[test]
    fn ersetzen_hinterlaesst_nie_eine_luecke() {
        let d = std::env::temp_dir().join(format!("cardfold-ersetzen-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("Probe.kdbx");
        ersetzen(&p, &vec![0u8; 300_000]).unwrap();
        let fertig = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|s| {
            let schreiber: Vec<_> = (1..=2u8).map(|f| { let p = &p; s.spawn(move || for _ in 0..25 { ersetzen(p, &vec![f; 300_000]).unwrap(); }) }).collect();
            let leser = s.spawn(|| while !fertig.load(std::sync::atomic::Ordering::SeqCst) {
                // Windows verweigert das Lesen im Augenblick des Umbenennens; fehlen darf die Datei nie.
                match std::fs::read(&p) {
                    Ok(b) => assert!(b.len() == 300_000 && b.iter().all(|x| *x == b[0]), "halbe Datei gelesen"),
                    Err(e) => assert_ne!(e.kind(), std::io::ErrorKind::NotFound, "Datei fehlt zwischendurch"),
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            });
            for t in schreiber { t.join().unwrap(); }
            fertig.store(true, std::sync::atomic::Ordering::SeqCst);
            leser.join().unwrap();
        });
        // Ein Ordner lässt sich nicht durch eine Datei ersetzen: Er bleibt, und es bleibt keine Zwischendatei liegen.
        let o = d.join("Ordner.kdbx");
        std::fs::create_dir(&o).unwrap();
        std::fs::write(o.join("Inhalt"), "x").unwrap();
        assert!(ersetzen(&o, b"neu").is_err());
        assert!(o.join("Inhalt").exists() && !d.join("Ordner.kdbx.cardfold-tmp").exists() && !d.join("Ordner.cardfold-tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Scheitert das Speichern, bleibt im Speicher nichts Halbes: neu angelegt, geändert und verschoben gelten als nicht geschehen,
    /// und der nächste Versuch gelingt vollständig.
    #[test]
    fn gescheitertes_speichern_aendert_nichts() {
        let d = ordner();
        let (mut a, e) = mit_eintrag(&d);
        let ziel = a.create_folder("Forum", "", "", None).unwrap();
        let gut = std::fs::read(&a.path).unwrap();
        Vault::open(&a.path, "Test-Passwort 123!").unwrap().change_password("Ganz-Anders-456!").unwrap();
        assert!(a.datei_geaendert());
        let mut neu = a.new_entry("login");
        neu.title = "Neu".into();
        let mut mein = e.clone();
        mein.set("URL", "https://forum.example");
        mein.folder = ziel.clone();
        assert!(a.upsert(&neu).is_err() && a.speichern_ab(&e, &mein).is_err() && a.upsert(&mein).is_err());
        let l = a.entries().0;
        assert_eq!(l.iter().map(|x| (x.title.clone(), x.values.clone(), x.folder.clone())).collect::<Vec<_>>(), [(e.title.clone(), e.values.clone(), e.folder.clone())]);
        assert!(!a.ungespeichert());
        // Hindernis weg: dieselben Aufrufe gelingen.
        std::fs::write(&a.path, gut).unwrap();
        a.upsert(&neu).unwrap();
        a.speichern_ab(&e, &mein).unwrap();
        let l = Vault::open(&a.path, "Test-Passwort 123!").unwrap().entries().0;
        assert_eq!(l.len(), 2);
        assert!(l.iter().any(|x| x.get("URL") == Some("https://forum.example") && x.folder == ziel));
        assert!(!a.datei_geaendert());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Das eigene Ändern des Passworts ist keine fremde Änderung.
    #[test]
    fn passwort_aendern() {
        let d = ordner();
        let (mut a, e) = mit_eintrag(&d);
        a.change_password("Ganz-Anders-456!").unwrap();
        a.upsert(&e).unwrap();
        assert!(!a.zusammengefuehrt && Vault::open(&a.path, "Ganz-Anders-456!").is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Während hier der Benutzername bearbeitet wird, ändert das Handy das Passwort: Beides gilt danach.
    #[test]
    fn abgleich_waehrend_der_bearbeitung() {
        let d = ordner();
        let (mut a, basis) = mit_eintrag(&d);
        let mut handy = basis.clone();
        handy.set("Password", "vom Handy");
        handy.set("Notes", "Handy");
        handy.tags.push("reise".into());
        std::thread::sleep(std::time::Duration::from_millis(1100)); // KDBX kennt nur ganze Sekunden
        a.upsert(&handy).unwrap();
        let mut mein = basis.clone();
        mein.set("UserName", "erika2");
        mein.set("Notes", "PC");
        mein.tags.push("forum".into());
        a.speichern_ab(&basis, &mein).unwrap();
        let e = a.entries().0.remove(0);
        assert_eq!((e.get("UserName"), e.get("Password"), e.get("Notes")), (Some("erika2"), Some("vom Handy"), Some("PC")));
        assert_eq!(e.tags, ["reise", "forum"]);
        // Inzwischen endgültig gelöscht: Die Eingabe geht trotzdem nicht verloren.
        a.delete_permanently(&e.uuid).unwrap();
        a.speichern_ab(&basis, &mein).unwrap();
        assert_eq!(a.entries().0.len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }
}
