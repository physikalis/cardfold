//! Entwurf des Editors, wenn der Tresor während des Bearbeitens gesperrt wird (gemeinsamer Kern, ohne Oberfläche).
//!
//! Ablage: `entwuerfe/<Tresordatei>/<Zeit>.entwurf` neben den Einstellungen; Inhalt `CFE1`, Zeitpunkt (ms, 8 Byte little
//! endian), Nonce (24 Byte), XChaCha20-Poly1305 über das JSON; Kennung und Zeitpunkt sind mit gesichert. Der Schlüssel
//! (32 zufällige Byte) steht nur im Tresor, in den gerätebezogenen Angaben, die der Abgleich nie überträgt. Ohne
//! Entsperren ist der Entwurf also nicht lesbar. Nach 24 Stunden wird er gelöscht.

use crate::design::CardDesign;
use crate::vault::{Entry, Vault};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const KENNUNG: &[u8; 4] = b"CFE1";
const KOPF: usize = 12;
const NONCE: usize = 24;
pub const GILT_MS: i64 = 24 * 3_600_000;
/// Beginnt mit `vault::SYNC_LOCAL_PREFIX`: bleibt auf diesem Gerät.
const SCHLUESSEL: &str = "cardfold.sync.local.entwurf";

/// Was der Editor beim Sperren enthielt.
#[derive(Clone, Debug, Default)]
pub struct Entwurf {
    pub neu: bool,
    pub eintrag: Value,
    /// Stand, mit dem die Bearbeitung begann (für `Vault::speichern_ab`)
    pub basis: Value,
    pub titel: String,
    pub bank: Option<String>,
    pub bank_gewaehlt: bool,
    /// Noch nicht gespeicherte Anhänge und zum Entfernen vorgemerkte
    pub anhaenge: Vec<(String, Vec<u8>)>,
    pub entfernt: Vec<String>,
}

pub fn eintrag_json(e: &Entry) -> Value {
    json!({"uuid": e.uuid, "titel": e.title, "geaendert": e.modified.and_utc().timestamp_millis(), "typ": e.type_id, "werte": e.values, "design": e.design.as_ref().map(|d| d.to_json()), "tags": e.tags,
           "favorit": e.favorite, "ordner": e.folder, "geschuetzt": e.protected})
}

/// Bearbeitete Angaben auf den Eintrag `e` übertragen, wie er jetzt im Tresor steht (bzw. auf einen neuen).
pub fn eintrag_setzen(e: &mut Entry, j: &Value) {
    let texte = |k: &str| j[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    e.values = j["werte"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
    e.type_id = j["typ"].as_str().unwrap_or(&e.type_id).to_string();
    e.design = CardDesign::from_json(&j["design"]);
    e.tags = texte("tags");
    e.favorite = j["favorit"].as_bool().unwrap_or(false);
    e.folder = j["ordner"].as_str().unwrap_or("").to_string();
    e.protected = texte("geschuetzt").into_iter().collect();
}

impl Entwurf {
    /// Die Ausgangsfassung als Eintrag; `jetzt` liefert, was der Entwurf nicht kennt.
    pub fn basis(&self, jetzt: &Entry) -> Entry {
        let mut b = jetzt.clone();
        if let Some(t) = self.basis["geaendert"].as_i64().and_then(chrono::DateTime::from_timestamp_millis) {
            eintrag_setzen(&mut b, &self.basis);
            b.title = self.basis["titel"].as_str().unwrap_or("").to_string();
            b.modified = t.naive_utc();
        }
        b
    }

    fn json(&self) -> Value {
        let a: Vec<Value> = self.anhaenge.iter().map(|(n, b)| json!({"name": n, "inhalt": STANDARD.encode(b)})).collect();
        json!({"neu": self.neu, "eintrag": self.eintrag, "basis": self.basis, "titel": self.titel, "bank": self.bank, "bankGewaehlt": self.bank_gewaehlt, "anhaenge": a, "entfernt": self.entfernt})
    }

    fn aus(j: &Value) -> Option<Entwurf> {
        Some(Entwurf {
            neu: j["neu"].as_bool()?, eintrag: j["eintrag"].clone(), basis: j["basis"].clone(), titel: j["titel"].as_str()?.to_string(),
            bank: j["bank"].as_str().map(String::from), bank_gewaehlt: j["bankGewaehlt"].as_bool().unwrap_or(false),
            anhaenge: j["anhaenge"].as_array()?.iter().filter_map(|a| Some((a["name"].as_str()?.to_string(), STANDARD.decode(a["inhalt"].as_str()?).ok()?))).collect(),
            entfernt: j["entfernt"].as_array()?.iter().filter_map(|n| n.as_str().map(String::from)).collect(),
        })
    }
}

fn schluessel(v: &Vault) -> Option<[u8; 32]> { STANDARD.decode(v.meta_text(SCHLUESSEL)?).ok()?.try_into().ok() }

/// Schlüssel des Tresors; beim ersten Entwurf entsteht er und wird mit dem Tresor gespeichert.
fn schluessel_anlegen(v: &mut Vault) -> Result<[u8; 32], String> {
    if let Some(k) = schluessel(v) { return Ok(k); }
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|e| e.to_string())?;
    v.set_meta_text(SCHLUESSEL, Some(STANDARD.encode(k)));
    // Ein Schlüssel, der nicht in der Datei steht, öffnet später keinen Entwurf.
    if let Err(e) = v.save() { v.set_meta_text(SCHLUESSEL, None); return Err(e.to_string()); }
    Ok(k)
}

fn verschluesseln(k: &[u8; 32], jetzt: i64, klar: &[u8]) -> Result<Vec<u8>, String> {
    let mut aus = [KENNUNG.as_slice(), &jetzt.to_le_bytes()].concat();
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let c = XChaCha20Poly1305::new(k.into()).encrypt((&nonce).into(), Payload { msg: klar, aad: &aus }).map_err(|e| e.to_string())?;
    aus.extend_from_slice(&nonce);
    aus.extend(c);
    Ok(aus)
}

fn zeit(b: &[u8]) -> Option<i64> { b.strip_prefix(KENNUNG)?.get(..8).map(|z| i64::from_le_bytes(z.try_into().unwrap())) }

fn gilt(b: &[u8], jetzt: i64) -> bool { zeit(b).is_some_and(|z| (0..GILT_MS).contains(&(jetzt - z))) }

fn entschluesseln(k: &[u8; 32], jetzt: i64, b: &[u8]) -> Option<Vec<u8>> {
    if !gilt(b, jetzt) || b.len() < KOPF + NONCE { return None; }
    let nonce: [u8; NONCE] = b[KOPF..KOPF + NONCE].try_into().ok()?;
    XChaCha20Poly1305::new(k.into()).decrypt((&nonce).into(), Payload { msg: &b[KOPF + NONCE..], aad: &b[..KOPF] }).ok()
}

fn ordner(dir: &Path, v: &Path) -> PathBuf { dir.join("entwuerfe").join(v.file_name().unwrap_or_default()) }

pub fn ablegen(dir: &Path, v: &mut Vault, e: &Entwurf, jetzt: i64) -> Result<PathBuf, String> {
    let b = verschluesseln(&schluessel_anlegen(v)?, jetzt, e.json().to_string().as_bytes())?;
    let o = ordner(dir, &v.path);
    std::fs::create_dir_all(&o).map_err(|e| e.to_string())?;
    let (p, neu) = (o.join(format!("{jetzt}.entwurf")), o.join(format!("{jetzt}.neu")));
    std::fs::write(&neu, b).and_then(|_| std::fs::rename(&neu, &p)).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Gültige Entwürfe dieses Tresors, ältester zuerst.
pub fn liste(dir: &Path, v: &Vault, jetzt: i64) -> Vec<(PathBuf, Entwurf)> {
    let Some(k) = schluessel(v) else { return vec![] };
    let mut l: Vec<PathBuf> = std::fs::read_dir(ordner(dir, &v.path)).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|x| x == "entwurf")).collect();
    l.sort();
    l.into_iter().filter_map(|p| { let j = serde_json::from_slice(&entschluesseln(&k, jetzt, &std::fs::read(&p).ok()?)?).ok()?; Some((p, Entwurf::aus(&j)?)) }).collect()
}

/// Abgelaufenes und Unvollständiges löschen; geht ohne Entsperren.
pub fn aufraeumen(dir: &Path, jetzt: i64) {
    for o in std::fs::read_dir(dir.join("entwuerfe")).into_iter().flatten().flatten() {
        for p in std::fs::read_dir(o.path()).into_iter().flatten().flatten().map(|d| d.path()) {
            if !std::fs::read(&p).is_ok_and(|b| p.extension().is_some_and(|x| x == "entwurf") && gilt(&b, jetzt)) { let _ = std::fs::remove_file(&p); }
        }
    }
}

/// Tresor entfernt: seine Entwürfe auch.
pub fn vergessen(dir: &Path, tresor: &Path) { let _ = std::fs::remove_dir_all(ordner(dir, tresor)); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_mit_dem_tresor_lesbar_und_nach_einem_tag_weg() {
        let d = std::env::temp_dir().join(format!("cardfold-entwurf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut v = Vault::create(&d.join("A.kdbx"), "Testpasswort 1", "A").unwrap();
        let mut fremd = Vault::create(&d.join("B.kdbx"), "Testpasswort 1", "B").unwrap();
        let mut e = v.new_entry("login");
        e.set("UserName", "erika");
        e.set("Password", "streng geheim");
        e.tags = vec!["Reise".into()];
        let ent = Entwurf { neu: true, eintrag: eintrag_json(&e), basis: Value::Null, titel: "Mustershop".into(), bank: None, bank_gewaehlt: false,
                            anhaenge: vec![("a.txt".into(), b"Anhang".to_vec())], entfernt: vec!["b.txt".into()] };
        let p = ablegen(&d, &mut v, &ent, 1_000).unwrap();
        let roh = std::fs::read(&p).unwrap();
        for klar in ["geheim", "erika", "Mustershop", "a.txt"] { assert!(!roh.windows(klar.len()).any(|w| w == klar.as_bytes()), "{klar} im Klartext"); }
        // Auch nach erneutem Öffnen lesbar: Der Schlüssel ist mit dem Tresor gespeichert.
        let v = Vault::open(&d.join("A.kdbx"), "Testpasswort 1").unwrap();
        let (_, z) = liste(&d, &v, 2_000).pop().unwrap();
        let mut neu = fremd.new_entry("login");
        eintrag_setzen(&mut neu, &z.eintrag);
        assert_eq!((neu.values, neu.tags, z.titel, z.anhaenge, z.entfernt, z.neu), (e.values, e.tags, ent.titel.clone(), ent.anhaenge.clone(), ent.entfernt.clone(), true));
        // Fremder Tresor, verfälschte Zeit, abgelaufen
        let k = schluessel_anlegen(&mut fremd).unwrap();
        assert!(entschluesseln(&k, 2_000, &roh).is_none());
        let mut spaeter = roh.clone();
        spaeter[4] ^= 1;
        assert!(entschluesseln(&schluessel(&v).unwrap(), 2_000, &spaeter).is_none());
        assert!(liste(&d, &v, 1_000 + GILT_MS).is_empty());
        aufraeumen(&d, GILT_MS);
        assert!(p.exists());
        aufraeumen(&d, 1_000 + GILT_MS);
        assert!(!p.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
