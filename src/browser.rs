//! Browser-Anschluss: Cardfold spricht das Protokoll der Erweiterung „KeePassXC-Browser“ (Firefox, Chrome, Edge,
//! Brave, Vivaldi, Opera). Der Browser startet `cardfold-browser.exe` (Native Messaging); das leitet die Nachrichten
//! an das laufende Cardfold weiter. Verschlüsselt wird wie bei KeePassXC mit NaCl-Box (X25519, XSalsa20-Poly1305).
//!
//! Verknüpfungen stehen wie bei KeePassXC in den Tresor-Metadaten (`KPXC_BROWSER_<Name>` = öffentlicher Schlüssel),
//! ein Browser bleibt also auch dann verbunden, wenn man denselben Tresor in KeePassXC öffnet.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_box::{aead::Aead, PublicKey, SalsaBox, SecretKey};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

pub use crate::browser_schluessel::{increment_nonce, random_key, Schluessel, VERSION};

pub const HOST_NAME: &str = "org.keepassxc.keepassxc_browser";
/// Name für die eigene Erweiterung (browser/erweiterung).
pub const HOST_EIGEN: &str = "de.physikalis.cardfold";
/// Zusatzfelder mit diesem Namensanfang füllt KeePassXC-Browser in selbst gewählte Felder.
pub const KPH: &str = "KPH: ";
pub const ASSOC_PREFIX: &str = "KPXC_BROWSER_";
pub const CREATED_PREFIX: &str = "_CREATED_";

// Fehlernummern wie bei KeePassXC.
pub const E_NOT_OPENED: u8 = 1;
pub const E_NO_HASH: u8 = 2;
pub const E_NO_CLIENT_KEY: u8 = 3;
pub const E_DECRYPT: u8 = 4;
pub const E_CANCELLED: u8 = 6;
pub const E_ENCRYPT: u8 = 7;
pub const E_ASSOCIATION: u8 = 8;
pub const E_INCORRECT_ACTION: u8 = 12;
pub const E_EMPTY_MESSAGE: u8 = 13;
pub const E_NO_URL: u8 = 14;
pub const E_NO_LOGINS: u8 = 15;
pub const E_NO_GROUPS: u8 = 16;
pub const E_CREATE_GROUP: u8 = 17;
pub const E_NO_UUID: u8 = 18;

pub fn error_text(code: u8) -> &'static str {
    match code {
        1 => "Database not opened",
        2 => "Database hash not available",
        3 => "Client public key not received",
        4 => "Cannot decrypt message",
        6 => "Action cancelled or denied",
        7 => "Message encryption failed.",
        8 => "KeePassXC association failed, try again",
        12 => "Incorrect action",
        13 => "Empty message received",
        14 => "No URL provided",
        15 => "No logins found",
        16 => "No groups found",
        17 => "Cannot create new group",
        18 => "No valid UUID provided",
        _ => "Unknown error",
    }
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Cardfold speichert UUIDs als Base64, die Erweiterung erwartet Hex.
pub fn b64_to_hex(s: &str) -> String { B64.decode(s).map(|b| hex(&b)).unwrap_or_default() }
pub fn hex_to_b64(s: &str) -> Option<String> { unhex(s).filter(|b| b.len() == 16).map(|b| B64.encode(b)) }

/// Eine passende Anmeldung für die Erweiterung.
#[derive(Clone, Debug, PartialEq)]
pub struct Login { pub uuid: String, pub name: String, pub login: String, pub password: String, pub group: String,
                   /// Aktueller Zwei-Faktor-Code (leer, wenn der Eintrag keinen hat)
                   pub totp: String,
                   /// Zusatzfelder „KPH: …“ nach Namen sortiert
                   pub felder: Vec<(String, String)> }

/// Ordnerbaum für „In Gruppe speichern“.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupNode { pub name: String, pub uuid: String, pub children: Vec<GroupNode> }

impl GroupNode {
    fn to_json(&self) -> Value {
        json!({"name": self.name, "uuid": self.uuid, "children": self.children.iter().map(GroupNode::to_json).collect::<Vec<_>>()})
    }
}

/// Neue oder geänderte Anmeldung aus dem Browser.
#[derive(Clone, Debug, Default)]
pub struct SetLogin { pub url: String, pub submit_url: String, pub login: String, pub password: String, pub uuid: String, pub group: String, pub group_uuid: String }

/// Zugriff auf Cardfold. Die Aufrufe blockieren, bis Cardfold geantwortet hat (auch während einer Rückfrage).
pub trait Backend {
    /// Kennung des Tresors (SHA-256 der Wurzel-UUID); None = gesperrt. Sind mehrere offen, geht einer aus `bekannt` vor
    /// (mit ihm ist die Erweiterung verknüpft). `unlock` = Cardfold nach vorn holen.
    /// Muss wie `test_associate` sofort antworten: Die Erweiterung wartet nur 500 ms.
    fn db_hash(&mut self, unlock: bool, bekannt: &[String]) -> Option<String>;
    /// Tresor `hash` nach Rückfrage mit der eigenen (`eigene`) oder der KeePassXC-Erweiterung verknüpfen; liefert den Namen der Verknüpfung.
    fn associate(&mut self, browser: &str, id_key: &str, hash: &str, eigene: bool) -> Result<String, u8>;
    fn test_associate(&mut self, id: &str, key: &str) -> Result<bool, u8>;
    fn logins(&mut self, keys: &[(String, String)], url: &str, submit_url: &str) -> Result<Vec<Login>, u8>;
    fn set_login(&mut self, keys: &[(String, String)], l: SetLogin) -> Result<(), u8>;
    fn generate_password(&mut self) -> Option<String>;
    fn lock(&mut self);
    fn groups(&mut self, keys: &[(String, String)]) -> Result<GroupNode, u8>;
    fn create_group(&mut self, keys: &[(String, String)], path: &str) -> Result<(String, String), u8>;
    /// Aktueller Zwei-Faktor-Code des Eintrags (UUID als Hex); None = gesperrt, unbekannt oder ohne Code.
    fn totp(&mut self, _uuid_hex: &str) -> Option<String> { None }
    /// Auto-Type in das Fenster, das gerade vorn ist; `suche` = Domain der Seite.
    fn autotype(&mut self, _suche: &str) {}
    /// Ist in diesem Browser auch KeePassXC-Browser verbunden?
    fn kpxc(&self, _browser: &str) -> bool { false }
    /// Anfragen der eigenen Erweiterung (src/browser_eigen.rs).
    fn eigen(&mut self, _action: &str, _keys: &[(String, String)], _m: &Value) -> Result<Value, u8> { Err(E_INCORRECT_ACTION) }
}

/// Was eine Erweiterung schon gesagt hat und nicht jedes Mal wiederholt.
#[derive(Default)]
struct Merk {
    /// Kennungen der Tresore, mit denen sie verknüpft ist (`connectedKeys`)
    tresore: Vec<String>,
    /// Zuletzt bestätigte Verknüpfung: „set-login“, Ordnerliste und neuer Ordner kommen ohne Schlüssel.
    verknuepft: Option<(String, String)>,
}

/// Eine Verbindung zu einem Browser (ein Schlüsselpaar je Sitzung). Kopien teilen sich das Gemerkte.
#[derive(Clone)]
pub struct Session {
    sk: SecretKey,
    client_pk: Option<PublicKey>,
    /// Anzeigename des Browsers für die Rückfrage („Firefox“, „Chrome“, „Edge“).
    pub browser: String,
    /// Die eigene Erweiterung: nur sie bekommt Karten und die übrigen Aktionen `cardfold-…`.
    pub eigene: bool,
    merk: Arc<Mutex<Merk>>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }

fn nonce24(b64: &str) -> Option<[u8; 24]> { B64.decode(b64).ok()?.try_into().ok() }

pub fn error_reply(action: &str, code: u8) -> Value {
    json!({"action": action, "errorCode": code.to_string(), "error": error_text(code)})
}

/// Schlüssel der Anfrage: `keys: [{id, key}]` (get-logins) oder einzeln `id`/`key`.
fn keys_of(m: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = m.get("keys").and_then(Value::as_array).map(|a| a.iter()
        .map(|k| (s(k, "id").to_string(), s(k, "key").to_string())).filter(|(i, k)| !i.is_empty() && !k.is_empty()).collect()).unwrap_or_default();
    if out.is_empty() && !s(m, "id").is_empty() && !s(m, "key").is_empty() { out.push((s(m, "id").to_string(), s(m, "key").to_string())); }
    out
}

/// Schlüssel aus dem Schlüsseltausch, nach `clientID` der Erweiterung (die neuesten zuerst). Wie KeePassXC über
/// Verbindungen hinweg gemerkt: Baut die Erweiterung die Verbindung neu auf (neuer Vermittler, neue Sitzung),
/// wiederholt sie den Schlüsseltausch nicht und schickt gleich verschlüsselte Anfragen mit derselben `clientID`.
static KEYS: Mutex<Vec<(String, [u8; 32], [u8; 32])>> = Mutex::new(Vec::new());
const KEYS_MAX: usize = 16;

fn remember(client_id: &str, sk: &SecretKey, pk: &PublicKey) {
    if client_id.is_empty() { return; }
    let mut k = KEYS.lock().unwrap();
    k.retain(|(c, _, _)| c != client_id);
    k.insert(0, (client_id.to_string(), sk.to_bytes(), *pk.as_bytes()));
    k.truncate(KEYS_MAX);
}

fn recall(client_id: &str) -> Option<(SecretKey, PublicKey)> {
    if client_id.is_empty() { return None; }
    KEYS.lock().unwrap().iter().find(|(c, _, _)| c == client_id).map(|(_, sk, pk)| (SecretKey::from(*sk), PublicKey::from(*pk)))
}

impl Session {
    pub fn new(browser: &str) -> Session { Session { sk: random_key(), client_pk: None, browser: browser.to_string(), eigene: false, merk: Arc::default() } }

    /// Sofort zu beantworten (die Erweiterung wartet höchstens 500 ms); alles andere darf dauern.
    pub fn eilig(req: &Value) -> bool { matches!(s(req, "action"), "change-public-keys" | "get-databasehash" | "test-associate") }

    /// Schlüssel der Anfrage, sonst die gemerkte Verknüpfung.
    fn schluessel(&self, m: &Value) -> Result<Vec<(String, String)>, u8> {
        let k = keys_of(m);
        if !k.is_empty() { return Ok(k); }
        self.merk.lock().unwrap().verknuepft.clone().map(|v| vec![v]).ok_or(E_ASSOCIATION)
    }

    /// Schlüssel der Erweiterung, vom Vermittler übergeben oder gerade getauscht.
    pub fn uebernehmen(&mut self, k: Schluessel) {
        remember(&k.client_id, &k.sk, &k.pk);
        self.sk = k.sk;
        self.client_pk = Some(k.pk);
    }

    fn seal(&self, inner: &Value, nonce: &[u8; 24]) -> Option<String> {
        let b = SalsaBox::new(self.client_pk.as_ref()?, &self.sk);
        b.encrypt(nonce.into(), inner.to_string().as_bytes()).ok().map(|c| B64.encode(c))
    }

    fn open(&self, msg: &str, nonce: &[u8; 24]) -> Option<Value> {
        let b = SalsaBox::new(self.client_pk.as_ref()?, &self.sk);
        let plain = b.decrypt(nonce.into(), B64.decode(msg).ok()?.as_slice()).ok()?;
        serde_json::from_slice(&plain).ok()
    }

    /// Eine Nachricht des Browsers beantworten. None = keine Antwort (kommt nicht vor, außer bei leerer Eingabe).
    pub fn handle(&mut self, be: &mut dyn Backend, req: &Value) -> Option<Value> {
        let action = s(req, "action");
        if action.is_empty() { return None; }
        if action == "change-public-keys" {
            let Some((k, antwort)) = crate::browser_schluessel::tausch(req) else { return Some(error_reply(action, E_NO_CLIENT_KEY)) };
            self.uebernehmen(k);
            return Some(antwort);
        }
        // Neue Verbindung ohne eigenen Schlüsseltausch: Schlüssel der Erweiterung von früher übernehmen.
        if self.client_pk.is_none() {
            if let Some((sk, pk)) = recall(s(req, "clientID")) { self.sk = sk; self.client_pk = Some(pk); }
        }
        if self.client_pk.is_none() { return Some(error_reply(action, E_NO_CLIENT_KEY)); }
        let Some(nonce) = nonce24(s(req, "nonce")) else { return Some(error_reply(action, E_DECRYPT)) };
        if s(req, "message").is_empty() { return Some(error_reply(action, E_EMPTY_MESSAGE)); }
        let Some(m) = self.open(s(req, "message"), &nonce) else { return Some(error_reply(action, E_DECRYPT)) };
        let unlock = s(req, "triggerUnlock") == "true" || s(&m, "triggerUnlock") == "true";
        let reply = self.dispatch(be, action, &m, unlock);
        let params = match reply { Ok(p) => p, Err(code) => return Some(error_reply(action, code)) };
        let next: [u8; 24] = increment_nonce(&nonce).try_into().unwrap();
        let mut inner = json!({"action": action, "version": VERSION, "success": "true", "nonce": B64.encode(next)});
        if let (Some(o), Value::Object(p)) = (inner.as_object_mut(), params) { o.extend(p); }
        let request_id = s(req, "requestID");
        if !request_id.is_empty() { inner["requestID"] = json!(request_id); }
        let Some(sealed) = self.seal(&inner, &next) else { return Some(error_reply(action, E_ENCRYPT)) };
        let mut out = json!({"action": action, "message": sealed, "nonce": B64.encode(next)});
        if !request_id.is_empty() { out["requestID"] = json!(request_id); }
        Some(out)
    }

    fn dispatch(&mut self, be: &mut dyn Backend, action: &str, m: &Value, unlock: bool) -> Result<Value, u8> {
        if let Some(l) = m.get("connectedKeys").and_then(Value::as_array) {
            self.merk.lock().unwrap().tresore = l.iter().filter_map(Value::as_str).map(String::from).collect();
        }
        let bekannt = self.merk.lock().unwrap().tresore.clone();
        let hash = |be: &mut dyn Backend, unlock: bool| be.db_hash(unlock, &bekannt).ok_or(E_NOT_OPENED);
        let merken = |id: &str, key: &str, h: &str| {
            let mut g = self.merk.lock().unwrap();
            g.verknuepft = Some((id.into(), key.into()));
            if !g.tresore.iter().any(|t| t == h) { g.tresore.push(h.into()); }
        };
        match action {
            "get-databasehash" => Ok(json!({"hash": hash(be, unlock)?})),
            "associate" => {
                let h = hash(be, true)?;
                let key = s(m, "key");
                let my_client = self.client_pk.as_ref().map(|k| B64.encode(k.as_bytes())).unwrap_or_default();
                if key.is_empty() || key != my_client { return Err(E_ASSOCIATION); }
                let id_key = if s(m, "idKey").is_empty() { key } else { s(m, "idKey") };
                let id = be.associate(&self.browser.clone(), id_key, &h, self.eigene)?;
                merken(&id, id_key, &h);
                Ok(json!({"hash": h, "id": id}))
            }
            "test-associate" => {
                let (id, key) = (s(m, "id"), s(m, "key"));
                if id.is_empty() || key.is_empty() { return Err(E_NOT_OPENED); }
                let h = hash(be, unlock)?;
                if !be.test_associate(id, key)? { return Err(E_ASSOCIATION); }
                merken(id, key, &h);
                Ok(json!({"hash": h, "id": id}))
            }
            "get-logins" => {
                let h = hash(be, unlock)?;
                let url = s(m, "url");
                if url.is_empty() { return Err(E_NO_URL); }
                let keys = self.schluessel(m)?;
                let list = be.logins(&keys, url, s(m, "submitUrl"))?;
                if list.is_empty() { return Err(E_NO_LOGINS); }
                // Wie KeePassXC: „totp“ nur bei Einträgen mit Zwei-Faktor-Code (die Erweiterung füllt damit das Codefeld)
                let entries: Vec<Value> = list.iter().map(|l| {
                    let mut j = json!({"login": l.login, "name": l.name, "password": l.password, "uuid": l.uuid, "group": l.group});
                    if !l.totp.is_empty() { j["totp"] = json!(l.totp); }
                    if !l.felder.is_empty() { j["stringFields"] = l.felder.iter().map(|(k, v)| json!({k.as_str(): v})).collect(); }
                    j
                }).collect();
                let id = if s(m, "id").is_empty() { keys[0].0.clone() } else { s(m, "id").to_string() };
                Ok(json!({"count": entries.len(), "entries": entries, "hash": h, "id": id}))
            }
            "set-login" => {
                let h = hash(be, unlock)?;
                let url = s(m, "url");
                if url.is_empty() { return Err(E_NO_URL); }
                let keys = self.schluessel(m)?;
                let uuid = s(m, "uuid");
                if !uuid.is_empty() && hex_to_b64(uuid).is_none() { return Err(E_NO_UUID); }
                let l = SetLogin { url: url.into(), submit_url: s(m, "submitUrl").into(), login: s(m, "login").into(), password: s(m, "password").into(),
                                   uuid: uuid.into(), group: s(m, "group").into(), group_uuid: s(m, "groupUuid").into() };
                be.set_login(&keys, l)?;
                Ok(json!({"count": null, "entries": null, "error": "success", "hash": h}))
            }
            "generate-password" => {
                let pw = be.generate_password().ok_or(E_CANCELLED)?;
                Ok(json!({"password": pw}))
            }
            "lock-database" => { be.lock(); Ok(json!({})) }
            "get-database-groups" => {
                hash(be, unlock)?;
                let root = be.groups(&self.schluessel(m)?)?;
                Ok(json!({"groups": {"groups": [root.to_json()]}}))
            }
            "create-new-group" => {
                hash(be, unlock)?;
                let name = s(m, "groupName");
                if name.trim().is_empty() { return Err(E_CREATE_GROUP); }
                let (n, u) = be.create_group(&self.schluessel(m)?, name)?;
                Ok(json!({"name": n, "uuid": u}))
            }
            "get-totp" => {
                hash(be, unlock)?;
                Ok(json!({"totp": be.totp(s(m, "uuid")).unwrap_or_default()}))
            }
            "request-autotype" => {
                hash(be, unlock)?;
                be.autotype(s(m, "search"));
                Ok(json!({}))
            }
            // Passkeys verwahrt Cardfold nicht. Ohne `response` überlässt die Erweiterung sie dem Browser, ohne Fehlermeldung.
            "passkeys-get" | "passkeys-register" => Ok(json!({})),
            a if self.eigene && a.starts_with("cardfold-") => {
                hash(be, unlock)?;
                let mut r = be.eigen(a, &self.schluessel(m)?, m)?;
                if a == "cardfold-liste" { r["kpxc"] = json!(be.kpxc(&self.browser)); }
                Ok(r)
            }
            _ => Err(E_INCORRECT_ACTION),
        }
    }
}

/// Eine Nachricht im Native-Messaging-Format lesen (4 Byte Länge, Little Endian, dann JSON).
pub fn read_frame(r: &mut impl std::io::Read) -> std::io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_le_bytes(len) as usize;
    if n > 4 * 1024 * 1024 { return Err(std::io::Error::other(crate::i18n::t("errMessageTooLarge"))); }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

pub fn write_frame(w: &mut impl std::io::Write, data: &[u8]) -> std::io::Result<()> {
    w.write_all(&(data.len() as u32).to_le_bytes())?;
    w.write_all(data)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Testvektor aus NaCl/libsodium (box.c): bestätigt Schlüsselableitung und dass der MAC vorn steht wie bei tweetnacl.
    #[test]
    fn nacl_box_vector() {
        let alicesk = unhex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a").unwrap();
        let bobpk = unhex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f").unwrap();
        let nonce = unhex("69696ee955b62b73cd62bda875fc73d68219e0036b7a0b37").unwrap();
        let m = unhex("be075fc53c81f2d5cf141316ebeb0c7b5228c52a4c62cbd44b66849b64244ffce5ecbaaf33bd751a1ac728d45e6c61296cdc3c01233561f41db66cce314adb310e3be8250c46f06dceea3a7fa1348057e2f6556ad6b1318a024a838f21af1fde048977eb48f59ffd4924ca1c60902e52f0a089bc76897040e082f937763848645e0705").unwrap();
        let sk = SecretKey::from(<[u8; 32]>::try_from(alicesk).unwrap());
        let pk = PublicKey::from(<[u8; 32]>::try_from(bobpk).unwrap());
        let n: [u8; 24] = nonce.try_into().unwrap();
        let c = SalsaBox::new(&pk, &sk).encrypt((&n).into(), m.as_slice()).unwrap();
        assert_eq!(c.len(), m.len() + 16);
        assert_eq!(hex(&c[..16]), "f3ffc7703f9400e52a7dfb4b3d3305d9");
        assert_eq!(hex(&c[16..32]), "8e993b9f48681273c29650ba32fc76ce");
    }

    #[test]
    fn nonce_increment() {
        assert_eq!(increment_nonce(&[0, 0, 0]), vec![1, 0, 0]);
        assert_eq!(increment_nonce(&[255, 255, 3]), vec![0, 0, 4]);
        assert_eq!(increment_nonce(&[255, 255]), vec![0, 0]);
    }

    /// Spielt die Erweiterung: Schlüsseltausch, Verknüpfen, Anmeldungen holen, speichern, Fehlerfälle.
    #[derive(Default)]
    struct Fake { open: bool, assoc: Vec<(String, String)>, saved: Vec<SetLogin>, tresore: Vec<&'static str>, getippt: Vec<String> }
    impl Backend for Fake {
        fn db_hash(&mut self, _u: bool, bekannt: &[String]) -> Option<String> {
            if !self.open { return None; }
            let t = if self.tresore.is_empty() { &["abc"][..] } else { &self.tresore };
            t.iter().find(|t| bekannt.iter().any(|b| b == *t)).or(t.first()).map(|t| t.to_string())
        }
        fn associate(&mut self, browser: &str, k: &str, _h: &str, _e: bool) -> Result<String, u8> { let id = format!("{browser} Test"); self.assoc.push((id.clone(), k.into())); Ok(id) }
        fn test_associate(&mut self, id: &str, key: &str) -> Result<bool, u8> { Ok(self.assoc.iter().any(|(i, k)| i == id && k == key)) }
        fn logins(&mut self, keys: &[(String, String)], url: &str, _s: &str) -> Result<Vec<Login>, u8> {
            if !keys.iter().any(|k| self.assoc.contains(k)) { return Err(E_ASSOCIATION); }
            Ok(if url.contains("example.com") { vec![Login { uuid: "00".repeat(16), name: "Shop".into(), login: "erika".into(), password: "pw\"1".into(), group: "Internet".into(), totp: "123456".into(), felder: vec![("KPH: Kunde".into(), "K-1".into()), ("KPH: PIN".into(), "99".into())] }] } else { vec![] })
        }
        fn set_login(&mut self, k: &[(String, String)], l: SetLogin) -> Result<(), u8> { if !self.assoc.contains(&k[0]) { return Err(E_ASSOCIATION); } self.saved.push(l); Ok(()) }
        fn generate_password(&mut self) -> Option<String> { Some("Gen-123".into()) }
        fn lock(&mut self) { self.open = false; }
        fn groups(&mut self, k: &[(String, String)]) -> Result<GroupNode, u8> { if !self.assoc.contains(&k[0]) { return Err(E_ASSOCIATION); } Ok(GroupNode { name: "Root".into(), uuid: "aa".into(), children: vec![] }) }
        fn create_group(&mut self, _k: &[(String, String)], p: &str) -> Result<(String, String), u8> { Ok((p.into(), "bb".into())) }
        fn totp(&mut self, u: &str) -> Option<String> { (u == "00".repeat(16)).then(|| "123456".into()) }
        fn autotype(&mut self, s: &str) { self.getippt.push(s.into()); }
        fn eigen(&mut self, a: &str, k: &[(String, String)], _m: &Value) -> Result<Value, u8> { assert!(self.assoc.contains(&k[0])); Ok(json!({"war": a})) }
    }

    fn public_key(b64: &str) -> Option<PublicKey> { Some(PublicKey::from(<[u8; 32]>::try_from(B64.decode(b64).ok()?).ok()?)) }

    struct Client { sk: SecretKey, server: Option<PublicKey>, nonce: [u8; 24], id: &'static str }
    impl Client {
        fn new() -> Client { Client { sk: random_key(), server: None, nonce: [7; 24], id: "x" } }
        fn pk(&self) -> String { B64.encode(self.sk.public_key().as_bytes()) }
        fn bump(&mut self) { let mut n = [0u8; 24]; getrandom::fill(&mut n).unwrap(); self.nonce = n; }
        fn call(&mut self, ses: &mut Session, be: &mut Fake, inner: Value) -> Value {
            self.bump();
            let action = inner["action"].as_str().unwrap().to_string();
            let b = SalsaBox::new(self.server.as_ref().unwrap(), &self.sk);
            let msg = B64.encode(b.encrypt((&self.nonce).into(), inner.to_string().as_bytes()).unwrap());
            let out = ses.handle(be, &json!({"action": action, "message": msg, "nonce": B64.encode(self.nonce), "clientID": self.id})).unwrap();
            if out.get("errorCode").is_some() { return out; }
            let n: [u8; 24] = B64.decode(out["nonce"].as_str().unwrap()).unwrap().try_into().unwrap();
            assert_eq!(n.to_vec(), increment_nonce(&self.nonce), "Antwort-Nonce = Anfrage-Nonce + 1");
            let plain = b.decrypt((&n).into(), B64.decode(out["message"].as_str().unwrap()).unwrap().as_slice()).unwrap();
            let v: Value = serde_json::from_slice(&plain).unwrap();
            assert_eq!(v["success"], "true");
            assert_eq!(v["nonce"], out["nonce"]);
            v
        }
    }

    #[test]
    fn protocol_roundtrip() {
        let mut be = Fake { open: true, ..Fake::default() };
        let mut ses = Session::new("Firefox");
        let mut c = Client::new();
        // Vor dem Schlüsseltausch: Fehler 3.
        assert_eq!(ses.handle(&mut be, &json!({"action": "get-databasehash", "message": "eA==", "nonce": B64.encode([0u8; 24])})).unwrap()["errorCode"], "3");
        let r = ses.handle(&mut be, &json!({"action": "change-public-keys", "publicKey": c.pk(), "nonce": B64.encode(c.nonce), "clientID": "x"})).unwrap();
        assert_eq!(r["success"], "true");
        assert_eq!(B64.decode(r["nonce"].as_str().unwrap()).unwrap(), increment_nonce(&c.nonce));
        c.server = public_key(r["publicKey"].as_str().unwrap());
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-databasehash"}))["hash"], "abc");
        // Verknüpfen: key muss der Sitzungsschlüssel sein.
        let bad = c.call(&mut ses, &mut be, json!({"action": "associate", "key": "AAAA", "idKey": "BBBB"}));
        assert_eq!(bad["errorCode"], "8");
        let id_key = B64.encode([9u8; 32]);
        // Noch nicht verknüpft: Anfragen ohne Schlüssel scheitern.
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "set-login", "id": "Firefox Test", "login": "u", "password": "p", "url": "https://neu.example.com", "submitUrl": ""}))["errorCode"], "8");
        let a = c.call(&mut ses, &mut be, json!({"action": "associate", "key": c.pk(), "idKey": id_key}));
        assert_eq!(a["id"], "Firefox Test");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "test-associate", "id": "Firefox Test", "key": id_key}))["id"], "Firefox Test");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "test-associate", "id": "Firefox Test", "key": "falsch"}))["errorCode"], "8");
        let l = c.call(&mut ses, &mut be, json!({"action": "get-logins", "url": "https://shop.example.com/a", "keys": [{"id": "Firefox Test", "key": id_key}]}));
        assert_eq!(l["count"], 1);
        assert_eq!(l["entries"][0]["password"], "pw\"1");
        assert_eq!(l["entries"][0]["totp"], "123456");
        assert_eq!(l["entries"][0]["stringFields"], json!([{"KPH: Kunde": "K-1"}, {"KPH: PIN": "99"}]));
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-totp", "uuid": "00".repeat(16)}))["totp"], "123456");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-totp", "uuid": "ff".repeat(16)}))["totp"], "");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-logins", "url": "https://other.org", "keys": [{"id": "Firefox Test", "key": id_key}]}))["errorCode"], "15");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-logins", "keys": [{"id": "Firefox Test", "key": id_key}]}))["errorCode"], "14");
        let s = c.call(&mut ses, &mut be, json!({"action": "set-login", "id": "Firefox Test", "login": "u", "password": "p", "url": "https://neu.example.com", "submitUrl": "https://neu.example.com/los", "downloadFavicon": "true", "group": "", "groupUuid": ""}));
        assert_eq!(s["error"], "success");
        assert_eq!(be.saved.len(), 1);
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "set-login", "id": "Firefox Test", "login": "u", "password": "p", "url": "https://x", "submitUrl": "https://x", "uuid": "zz"}))["errorCode"], "18");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "generate-password", "requestID": "ab12"}))["password"], "Gen-123");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-database-groups"}))["groups"]["groups"][0]["name"], "Root");
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "create-new-group", "groupName": "Neu"}))["name"], "Neu");
        for a in ["passkeys-get", "passkeys-register"] {
            let p = c.call(&mut ses, &mut be, json!({"action": a, "publicKey": {"challenge": "x"}, "origin": "https://example.com", "relatedOrigins": [], "keys": [{"id": "Firefox Test", "key": id_key}]}));
            assert!(p.get("response").is_none() && p.get("errorCode").is_none());
        }
        c.call(&mut ses, &mut be, json!({"action": "request-autotype", "search": "example.com"}));
        assert_eq!(be.getippt, ["example.com"]);
        // Karten nur für die eigene Erweiterung
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "cardfold-liste", "url": "https://x"}))["errorCode"], "12");
        ses.eigene = true;
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "cardfold-liste", "url": "https://x"}))["war"], "cardfold-liste");
        c.call(&mut ses, &mut be, json!({"action": "lock-database"}));
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-databasehash"}))["errorCode"], "1");
        // Kaputte Nachricht: Fehler 4.
        assert_eq!(ses.handle(&mut be, &json!({"action": "get-databasehash", "message": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "nonce": B64.encode([1u8; 24])})).unwrap()["errorCode"], "4");
    }

    /// Zwei offene Tresore: Es gilt der, mit dem die Erweiterung verknüpft ist, nicht der zuerst geöffnete.
    #[test]
    fn mehrere_tresore() {
        let mut be = Fake { open: true, tresore: vec!["eins", "zwei"], ..Fake::default() };
        let (mut c, mut ses) = (Client { id: "tresore", ..Client::new() }, Session::new("Firefox"));
        let r = ses.handle(&mut be, &json!({"action": "change-public-keys", "publicKey": c.pk(), "nonce": B64.encode(c.nonce), "clientID": c.id})).unwrap();
        c.server = public_key(r["publicKey"].as_str().unwrap());
        let mut hash = |k: Value| c.call(&mut ses, &mut be, json!({"action": "get-databasehash", "connectedKeys": k}))["hash"].clone();
        assert_eq!(hash(json!([])), "eins");
        assert_eq!(hash(json!(["fremd", "zwei"])), "zwei");
        assert_eq!(hash(json!(["zwei", "eins"])), "eins");
    }

    /// Die Erweiterung verbindet sich neu (neuer Vermittler, neue Sitzung) und schickt ohne erneuten
    /// Schlüsseltausch weiter: Cardfold muss die Schlüssel zur clientID noch kennen (wie KeePassXC).
    #[test]
    fn reconnect_keeps_keys() {
        let mut be = Fake { open: true, ..Fake::default() };
        // Eigene clientID: die Tests laufen parallel und teilen sich die gemerkten Schlüssel.
        let mut c = Client { id: "wiederverbindung", ..Client::new() };
        let mut ses = Session::new("Firefox");
        let r = ses.handle(&mut be, &json!({"action": "change-public-keys", "publicKey": c.pk(), "nonce": B64.encode(c.nonce), "clientID": c.id})).unwrap();
        c.server = public_key(r["publicKey"].as_str().unwrap());
        assert_eq!(c.call(&mut ses, &mut be, json!({"action": "get-databasehash"}))["hash"], "abc");
        let mut neu = Session::new("Firefox");
        assert_eq!(c.call(&mut neu, &mut be, json!({"action": "get-databasehash"}))["hash"], "abc", "Schlüssel nach Neuverbindung vergessen");
        // Cardfold neu gestartet: Der Vermittler hat die Schlüssel getauscht und übergibt sie.
        let mut c = Client { id: "neustart", ..Client::new() };
        let (k, r) = crate::browser_schluessel::tausch(&json!({"action": "change-public-keys", "publicKey": c.pk(), "nonce": B64.encode(c.nonce), "clientID": c.id})).unwrap();
        c.server = public_key(r["publicKey"].as_str().unwrap());
        let mut nach = Session::new("Firefox");
        nach.uebernehmen(Schluessel::aus_uebergabe(&k.uebergabe()).unwrap());
        assert_eq!(c.call(&mut nach, &mut be, json!({"action": "get-databasehash"}))["hash"], "abc");
        // Andere clientID ohne Schlüsseltausch: weiterhin Fehler 3.
        let mut fremd = Session::new("Edge");
        assert_eq!(fremd.handle(&mut be, &json!({"action": "get-databasehash", "message": "eA==", "nonce": B64.encode([0u8; 24]), "clientID": "unbekannt"})).unwrap()["errorCode"], "3");
    }

    #[test]
    fn frames() {
        let mut buf = vec![];
        write_frame(&mut buf, b"{\"a\":1}").unwrap();
        assert_eq!(&buf[..4], &[7, 0, 0, 0]);
        let mut r = buf.as_slice();
        assert_eq!(read_frame(&mut r).unwrap().unwrap(), b"{\"a\":1}");
        assert!(read_frame(&mut r).unwrap().is_none());
    }
}
