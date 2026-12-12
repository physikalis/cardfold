//! Ersatz für sync.rs in der Browserfassung: nur das, was vault.rs zum Lesen braucht.
//! Kein Netzwerk, keine Schlüssel; Erzeugen ist hier nie nötig.
use blake2::{Blake2s256, Digest};
use base64::Engine as _;

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn digest_hex(b: &[u8]) -> String { hex(&Blake2s256::digest(b)) }

#[derive(Clone)]
pub struct Identity { pub device_id: String, pub name: String, pub private: Vec<u8>, pub public: Vec<u8>, pub install_id: String }
impl Identity {
    pub fn generate(_name: &str, _install_id: &str) -> Identity { unreachable!("Browserfassung liest nur") }
    pub fn from_json(_s: &str) -> Option<Identity> { None }
    pub fn to_json(&self) -> String { String::new() }
    pub fn as_member(&self) -> Member { unreachable!("Browserfassung liest nur") }
}

#[derive(Clone)]
pub struct Group { pub sync_id: String, pub secret: Vec<u8> }
impl Group {
    pub fn generate() -> Group { unreachable!("Browserfassung liest nur") }
    pub fn from_json(_s: &str) -> Option<Group> { None }
    pub fn to_json(&self) -> String { String::new() }
}

#[derive(Clone)]
pub struct Member { pub id: String, pub name: String, pub public: Vec<u8>, pub added: i64, pub removed: Option<i64>, pub renamed: i64, pub kind: String }
impl Member {
    pub fn active(&self) -> bool { self.removed.is_none_or(|r| r < self.added) }
    fn from_value(v: &serde_json::Value) -> Option<Member> {
        Some(Member { id: v["id"].as_str()?.into(), name: v["name"].as_str().unwrap_or("").into(),
                      public: base64::engine::general_purpose::STANDARD.decode(v["public"].as_str().unwrap_or("")).unwrap_or_default(),
                      added: v["added"].as_i64().unwrap_or(0), removed: v["removed"].as_i64(), renamed: v["renamed"].as_i64().unwrap_or(0), kind: v["kind"].as_str().unwrap_or("pc").into() })
    }
}
pub fn members_from_json(s: Option<&str>) -> Vec<Member> {
    s.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).and_then(|v| v.as_array().map(|a| a.iter().filter_map(Member::from_value).collect())).unwrap_or_default()
}
pub fn members_to_json(_m: &[Member]) -> String { unreachable!("Browserfassung liest nur") }

#[derive(Clone)]
pub struct Snapshot { pub group: Group, pub me: Identity, pub members: Vec<Member>, pub vault_name: String, pub fingerprint: String, pub transfer: std::sync::Arc<(Vec<u8>, String)> }
