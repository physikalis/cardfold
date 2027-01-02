//! Anfragen der eigenen Browser-Erweiterung (browser/erweiterung), ohne Oberfläche und damit prüfbar.
//!
//! Die Liste nennt nur Titel und was ein Eintrag füllen kann. Werte gibt es erst nach einem Klick, für genau einen
//! Eintrag und nur für die Felder der Seite; Passwort und Code nur, wenn die Adresse passt. Cardfold prüft das selbst
//! und verlässt sich nicht auf die Erweiterung.

use crate::browser::{b64_to_hex, hex_to_b64, E_INCORRECT_ACTION, E_NO_LOGINS, E_NO_URL, E_NO_UUID, KPH};
use crate::klickfeld::reiner_wert;
use crate::vault::Entry;
use crate::{adressen, templates, totp, verweise::feld};
use serde_json::{json, Value};
use std::collections::HashSet;

/// Einträge eines Tresors samt Archivordnern.
pub struct Bestand<'a> { pub live: &'a [Entry], pub archiv: HashSet<String> }

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }

/// Verschlüsselte Seite oder der eigene Rechner.
pub fn sicher(url: &str) -> bool {
    let h = adressen::rechner(url).0;
    url.starts_with("https://") || (url.starts_with("http://") && (matches!(h.as_str(), "localhost" | "127.0.0.1" | "[::1]") || h.ends_with(".localhost")))
}

fn nummer(e: &Entry) -> Option<String> { e.get("Card Number").map(templates::digits).filter(|n| n.len() >= 12) }
fn mitglied(e: &Entry) -> Option<String> {
    ["Member Number", "Customer Number"].iter().find_map(|k| e.get(k).map(|n| reiner_wert("text", k, n))).filter(|n| !n.is_empty())
}
/// Zusatzfelder „KPH: …“ nach Namen sortiert, mit aufgelösten Verweisen.
pub fn kph(live: &[Entry], e: &Entry) -> Vec<(String, String)> {
    let mut k: Vec<(String, String)> = e.values.keys().filter(|k| k.starts_with(KPH)).map(|k| (k.clone(), feld(live, e, k))).filter(|(_, v)| !v.is_empty()).collect();
    k.sort();
    k
}

/// Benutzername; bei Kunden- und Vielfliegerkonten ist das oft die Nummer der Karte.
fn benutzer(live: &[Entry], e: &Entry) -> String {
    ["UserName", "Member Number", "Customer Number"].iter().map(|k| reiner_wert("text", k, &feld(live, e, k))).find(|w| !w.trim().is_empty()).unwrap_or_default()
}

/// Welche Felder der Eintrag füllen kann; Anmeldedaten nur bei passender Adresse.
fn rollen(live: &[Entry], e: &Entry, passt: bool) -> Vec<&'static str> {
    let mut r = vec![];
    if passt {
        if e.get("Password").is_some() { r.push("password"); }
        if totp::from_values(&e.values).is_some() { r.push("otp"); }
        if !benutzer(live, e).is_empty() { r.push("user"); }
        if !kph(live, e).is_empty() { r.push("kph"); }
    }
    if nummer(e).is_some() {
        r.push("number");
        for (k, n) in [("Expiry", "exp"), ("CVV", "cvv"), ("Cardholder", "holder")] { if e.get(k).is_some() { r.push(n); } }
    }
    if mitglied(e).is_some() { r.push("member"); }
    r
}

/// Alles, was auf dieser Seite in Frage kommt: passende Anmeldungen, Zahlungskarten, Kunden- und Mitgliedskarten.
pub fn liste(b: &[Bestand], url: &str) -> Value {
    let sicher = sicher(url);
    // Unverschlüsselt (Router, Drucker, NAS): nur Anmeldungen, und Werte erst nach einer Warnung in Cardfold
    let offen = !sicher && url.starts_with("http://");
    let mut out: Vec<(bool, Value)> = vec![];
    for t in b {
        for e in t.live {
            let stufe = if sicher || offen { adressen::treffer(t.live, e, url) } else { 0 };
            let r = rollen(t.live, e, stufe > 0);
            let art = if r.iter().any(|r| matches!(*r, "password" | "otp")) || (stufe > 0 && r == ["user"]) { "anmeldung" }
                else if r.contains(&"number") { "karte" } else if r.contains(&"member") { "mitglied" } else if r.contains(&"kph") { "anmeldung" } else { continue };
            if !sicher && art != "anmeldung" { continue; }
            let zusatz = match art {
                "karte" => nummer(e).map(|n| format!("•••• {}", &n[n.len() - 4..])).unwrap_or_default(),
                "mitglied" => mitglied(e).unwrap_or_default(),
                _ => benutzer(t.live, e),
            };
            out.push((t.archiv.contains(&e.folder), json!({"uuid": b64_to_hex(&e.uuid), "art": art, "name": feld(t.live, e, "Title"), "zusatz": zusatz,
                "rollen": r, "stufe": stufe, "stern": e.favorite})));
        }
    }
    // Archivierte nur, wenn es von derselben Art sonst nichts gibt.
    let aktuell: HashSet<String> = out.iter().filter(|(a, _)| !a).map(|(_, v)| s(v, "art").to_string()).collect();
    let mut l: Vec<Value> = out.into_iter().filter(|(a, v)| !a || !aktuell.contains(s(v, "art"))).map(|(_, v)| v).collect();
    l.sort_by_cached_key(|v| (std::cmp::Reverse(v["stufe"].as_u64()), !v["stern"].as_bool().unwrap_or(false), s(v, "name").to_lowercase(), s(v, "zusatz").to_lowercase()));
    json!({"eintraege": l, "unsicher": offen})
}

/// Muss der Nutzer in Cardfold zustimmen? Immer bei fremder Adresse und auf unverschlüsselten Seiten; nur für passende
/// Geräte im eigenen Netz genügt eine frühere Zustimmung (`gemerkt`).
pub fn fragen(url: &str, passt: bool, gemerkt: bool) -> bool { !passt || !(sicher(url) || (gemerkt && adressen::eigenes_netz(url))) }

/// Werte eines Eintrags für die gewünschten Felder. `rest` = Gültigkeit des Codes in Sekunden.
/// `erlaubt`: Der Nutzer hat in Cardfold zugestimmt, obwohl die Adresse nicht passt oder die Seite unverschlüsselt ist.
pub fn werte(b: &[Bestand], m: &Value, erlaubt: bool) -> Result<Value, u8> {
    let url = s(m, "url");
    if !sicher(url) && !(erlaubt && url.starts_with("http://")) { return Err(E_NO_URL); }
    let id = hex_to_b64(s(m, "uuid")).ok_or(E_NO_UUID)?;
    let (t, e) = b.iter().find_map(|t| t.live.iter().find(|e| e.uuid == id).map(|e| (t, e))).ok_or(E_NO_UUID)?;
    let kann = rollen(t.live, e, erlaubt || adressen::treffer(t.live, e, url) > 0);
    let will: HashSet<&str> = m["rollen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let (mut w, mut rest, mut felder) = (serde_json::Map::new(), None, vec![]);
    // Karten gehen nie unverschlüsselt hinaus.
    for r in kann.into_iter().filter(|r| will.contains(r) && (sicher(url) || !matches!(*r, "number" | "exp" | "cvv" | "holder"))) {
        let v = match r {
            "password" => feld(t.live, e, "Password"),
            "user" => benutzer(t.live, e),
            "otp" => { let c = totp::from_values(&e.values).ok_or(E_NO_LOGINS)?; rest = Some(c.remaining()); c.code() }
            "number" => nummer(e).unwrap_or_default(),
            "exp" => e.get("Expiry").and_then(templates::normalize_expiry).unwrap_or_default(),
            "cvv" => reiner_wert("secret", "CVV", e.get("CVV").unwrap_or("")),
            "holder" => e.get("Cardholder").unwrap_or("").to_string(),
            "member" => mitglied(e).unwrap_or_default(),
            _ => { felder = kph(t.live, e); continue }
        };
        if !v.is_empty() { w.insert(r.into(), json!(v)); }
    }
    let felder: Vec<Value> = felder.iter().map(|(k, v)| json!({"name": k[KPH.len()..].trim(), "wert": v})).collect();
    if w.is_empty() && felder.is_empty() { return Err(E_NO_LOGINS); }
    Ok(json!({"werte": w, "felder": felder, "rest": rest}))
}

/// Eingetippte Anmeldung: schon bekannt, geändert oder neu? Gibt nie ein gespeichertes Passwort preis.
pub fn pruefen(b: &[Bestand], m: &Value) -> Result<Value, u8> {
    let (url, user, pass) = (s(m, "url"), s(m, "user"), s(m, "pass"));
    if ursprung(url).is_none() { return Err(E_NO_URL); }
    let mut da: Vec<(u8, &[Entry], &Entry)> = b.iter().flat_map(|t| t.live.iter().map(|e| (adressen::treffer(t.live, e, url), t.live, e)))
        .filter(|(n, _, e)| *n > 0 && e.get("Password").is_some()).collect();
    da.sort_by_key(|(n, _, _)| std::cmp::Reverse(*n));
    let gleich = |live: &[Entry], e: &Entry| user.is_empty() || benutzer(live, e).eq_ignore_ascii_case(user);
    if da.iter().any(|(_, l, e)| gleich(l, e) && feld(l, e, "Password") == pass) { return Ok(json!({"status": "bekannt"})); }
    let passend: Vec<_> = da.iter().filter(|(_, l, e)| gleich(l, e)).collect();
    let adresse = adresse(url, s(m, "seite"));
    // Dieselbe Anmeldung liegt schon im Tresor, nur ohne diese Adresse: ergänzen statt doppelt anlegen.
    if passend.is_empty() && !user.is_empty() {
        let da = b.iter().flat_map(|t| t.live.iter().map(|e| (t.live, e))).find(|(l, e)| gleich(l, e) && !pass.is_empty() && feld(l, e, "Password") == pass);
        if let Some((l, e)) = da { return Ok(json!({"status": "adresse", "uuid": b64_to_hex(&e.uuid), "name": feld(l, e, "Title"), "adresse": adresse})); }
    }
    // Ohne Benutzername nur, wenn genau ein Eintrag in Frage kommt.
    Ok(match passend.first() {
        Some((_, l, e)) if !user.is_empty() || passend.len() == 1 => json!({"status": "geaendert", "uuid": b64_to_hex(&e.uuid), "name": feld(l, e, "Title"), "user": benutzer(l, e), "adresse": adresse}),
        _ => json!({"status": "neu", "adresse": adresse}),
    })
}

/// Adresse zum Speichern: die der Seite, auch wenn das Formular in einem Rahmen desselben Anbieters steckt (Apple:
/// Seite account.apple.com, Rahmen appleid.apple.com); bei einem fremden Rahmen dessen eigene.
pub fn adresse(url: &str, seite: &str) -> Option<String> {
    if adressen::passt(seite, url) > 0 && (sicher(seite) || !sicher(url)) { ursprung(seite) } else { None }.or_else(|| ursprung(url))
}

/// Anmeldungen nach Titel, Benutzer oder Adresse suchen, auch solche, deren Adresse nicht zur Seite passt.
pub fn suche(b: &[Bestand], text: &str, url: &str) -> Value {
    let t = text.trim().to_lowercase();
    let mut l: Vec<(String, Value)> = b.iter().flat_map(|x| x.live.iter().map(move |e| (x.live, e)))
        .filter(|(_, e)| !t.is_empty() && (e.get("Password").is_some() || totp::from_values(&e.values).is_some()))
        .filter_map(|(live, e)| {
            let (name, user, adr) = (feld(live, e, "Title"), benutzer(live, e), adressen::adressen(live, e));
            [&name, &user].into_iter().chain(&adr).any(|x| x.to_lowercase().contains(&t)).then(|| (name.to_lowercase(), json!({"uuid": b64_to_hex(&e.uuid), "name": name,
                "zusatz": user, "art": "anmeldung", "rollen": rollen(live, e, true), "stufe": adressen::treffer(live, e, url), "adresse": adr.first().map(|a| crate::import::host_of(a)).unwrap_or_default()})))
        }).collect();
    l.sort_by(|a, b| a.0.cmp(&b.0));
    json!({"eintraege": l.into_iter().take(12).map(|(_, v)| v).collect::<Vec<_>>()})
}

/// „https://konto.example.com:8443/pfad?x“ → „https://konto.example.com:8443“
pub fn ursprung(url: &str) -> Option<String> {
    let (schema, r) = url.split_once("://")?;
    let h = r.split(['/', '?', '#']).next().filter(|h| !h.is_empty() && !h.contains('@'))?;
    matches!(schema, "https" | "http").then(|| format!("{schema}://{h}"))
}

/// Anfrage ohne Rückfrage beantworten.
pub fn beantworten(b: &[Bestand], action: &str, m: &Value) -> Result<Value, u8> {
    match action {
        "cardfold-liste" => Ok(liste(b, s(m, "url"))),
        "cardfold-werte" => werte(b, m, false),
        "cardfold-pruefen" => pruefen(b, m),
        "cardfold-suche" => Ok(suche(b, s(m, "text"), s(m, "url"))),
        _ => Err(E_INCORRECT_ACTION),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u8, ordner: &str, werte: &[(&str, &str)]) -> Entry {
        use base64::Engine;
        let jetzt = chrono::NaiveDateTime::default();
        Entry { uuid: base64::engine::general_purpose::STANDARD.encode([n; 16]), type_id: "login".into(), title: format!("Eintrag {n}"),
            values: werte.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), design: None, attachments: vec![], tags: vec![], favorite: false, in_trash: false,
            created: jetzt, modified: jetzt, moved: None, folder: ordner.into(), protected: Default::default() }
    }
    fn hex(n: u8) -> String { format!("{n:02x}").repeat(16) }
    fn namen(v: &Value) -> Vec<String> { v["eintraege"].as_array().unwrap().iter().map(|x| format!("{}:{}", s(x, "art"), s(x, "name"))).collect() }

    fn live() -> Vec<Entry> {
        vec![e(1, "", &[("URL", "https://example.com"), ("UserName", "erika"), ("Password", "geheim1"), ("KPH: Filiale", "0815")]),
             e(2, "archiv", &[("URL", "https://example.com"), ("UserName", "alt"), ("Password", "geheim2")]),
             e(3, "", &[("URL", "https://www.example.com/konto"), (totp::KEY_OTP, "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP")]),
             e(4, "", &[("Card Number", "4111 1111 1111 1111"), ("Expiry", "08/29"), ("CVV", "1 23"), ("Cardholder", "ERIKA MUSTER"), ("PIN", "9876")]),
             e(5, "", &[("Member Number", "M 12 34")]),
             e(6, "", &[("URL", "https://andere.example"), ("UserName", "x"), ("Password", "geheim6")])]
    }

    #[test]
    fn liste_ohne_geheimnisse() {
        let l = live();
        let b = [Bestand { live: &l, archiv: ["archiv".to_string()].into() }];
        let v = liste(&b, "https://login.example.com/x");
        assert_eq!(namen(&v), ["anmeldung:Eintrag 1", "anmeldung:Eintrag 3", "karte:Eintrag 4", "mitglied:Eintrag 5"]);
        let t = v.to_string();
        for g in ["geheim", "4111", "9876", "\"123\"", "JBSW", "0815"] { assert!(!t.contains(g), "{g} in der Liste"); }
        // Nur noch archivierte Anmeldung: dann doch anbieten.
        let b = [Bestand { live: &l[1..2], archiv: ["archiv".to_string()].into() }];
        assert_eq!(namen(&liste(&b, "https://example.com")), ["anmeldung:Eintrag 2"]);
        // Zustimmung: fremde Adresse und öffentliche http-Seite immer, Gerät im eigenen Netz einmal
        for (url, passt, gemerkt, soll) in [("https://example.com", true, false, false), ("https://example.com", false, true, true), ("http://example.com", true, true, true),
                                            ("http://fritz.box", true, false, true), ("http://fritz.box", true, true, false), ("http://192.168.1.1", false, true, true), ("http://localhost:3000", true, false, false)] {
            assert_eq!(fragen(url, passt, gemerkt), soll, "{url} {passt} {gemerkt}");
        }
        // Unverschlüsselte Seite: nur Anmeldungen, gekennzeichnet
        let b = [Bestand { live: &l, archiv: ["archiv".to_string()].into() }];
        let v = liste(&b, "http://example.com");
        assert_eq!((namen(&v), &v["unsicher"]), (vec!["anmeldung:Eintrag 1".to_string(), "anmeldung:Eintrag 3".into()], &json!(true)));
        assert!(namen(&liste(&b, "ftp://example.com")).is_empty());
    }

    #[test]
    fn werte_nur_fuer_gewuenschte_felder_und_passende_seite() {
        let l = live();
        let b = [Bestand { live: &l, archiv: HashSet::new() }];
        let w = |n: u8, url: &str, r: Value| werte(&b, &json!({"uuid": hex(n), "url": url, "rollen": r}), false);
        assert_eq!(w(1, "https://example.com", json!(["password", "user"])).unwrap()["werte"], json!({"password": "geheim1", "user": "erika"}));
        assert_eq!(w(1, "https://example.com", json!(["kph"])).unwrap()["felder"], json!([{"name": "Filiale", "wert": "0815"}]));
        assert_eq!(w(1, "https://boese.example", json!(["password", "user", "kph"])), Err(E_NO_LOGINS));
        assert_eq!(w(1, "http://example.com", json!(["password"])), Err(E_NO_URL));
        let c = w(3, "https://example.com", json!(["otp"])).unwrap();
        assert!(s(&c["werte"], "otp").len() == 6 && c["rest"].as_u64().unwrap() <= 30);
        assert_eq!(w(4, "https://laden.example", json!(["number", "exp"])).unwrap()["werte"], json!({"number": "4111111111111111", "exp": "08/29"}));
        assert_eq!(w(4, "https://laden.example", json!(["cvv", "holder", "password"])).unwrap()["werte"], json!({"cvv": "123", "holder": "ERIKA MUSTER"}));
        assert_eq!(w(4, "http://laden.example", json!(["number"])), Err(E_NO_URL));
        assert_eq!(w(5, "https://laden.example", json!(["member"])).unwrap()["werte"], json!({"member": "M1234"}));
        assert_eq!(w(9, "https://laden.example", json!(["member"])), Err(E_NO_UUID));
        // Nach der Zustimmung in Cardfold auch bei anderer Adresse, aber nie unverschlüsselt.
        let f = |url: &str| werte(&b, &json!({"uuid": hex(1), "url": url, "rollen": ["password"]}), true);
        assert_eq!(f("https://rahmen.example").unwrap()["werte"], json!({"password": "geheim1"}));
        assert_eq!(f("http://rahmen.example").unwrap()["werte"], json!({"password": "geheim1"}));
        assert_eq!(f("ftp://rahmen.example"), Err(E_NO_URL));
        assert_eq!(werte(&b, &json!({"uuid": hex(4), "url": "http://laden.example", "rollen": ["number", "cvv"]}), true), Err(E_NO_LOGINS));
    }

    #[test]
    fn speicherfrage() {
        let l = live();
        let b = [Bestand { live: &l, archiv: HashSet::new() }];
        let p = |url: &str, u: &str, k: &str| pruefen(&b, &json!({"url": url, "user": u, "pass": k})).unwrap();
        assert_eq!(p("https://example.com", "Erika", "geheim1")["status"], "bekannt");
        assert_eq!(p("https://example.com", "erika", "neu")["uuid"], hex(1));
        assert_eq!(p("https://example.com", "max", "neu")["status"], "neu");
        assert_eq!(p("https://example.com", "", "neu")["status"], "neu", "zwei Konten: nicht raten");
        assert_eq!(p("https://andere.example", "", "neu")["status"], "geaendert");
        assert!(!p("https://example.com", "erika", "neu").to_string().contains("geheim"));
        // Vorab angelegter Eintrag mit anderer Adresse
        let v = p("https://neu.example", "x", "geheim6");
        assert_eq!((&v["status"], &v["uuid"]), (&json!("adresse"), &json!(hex(6))));
        assert_eq!(p("https://neu.example", "x", "anders")["status"], "neu");
    }

    #[test]
    fn rahmen_desselben_anbieters() {
        assert_eq!(adresse("https://appleid.apple.com/widget/", "https://account.apple.com/account").as_deref(), Some("https://account.apple.com"));
        assert_eq!(adresse("https://login.example", "https://laden.example.org/a").as_deref(), Some("https://login.example"));
        assert_eq!(adresse("https://a.github.io", "https://b.github.io").as_deref(), Some("https://a.github.io"));
        assert_eq!(adresse("https://example.com/x", "").as_deref(), Some("https://example.com"));
        assert_eq!(adresse("https://login.example.com", "http://example.com").as_deref(), Some("https://login.example.com"));
        let l = [e(1, "", &[("URL", "https://account.apple.com"), ("UserName", "erika"), ("Password", "p")])];
        let b = [Bestand { live: &l, archiv: HashSet::new() }];
        for (rahmen, n) in [("https://appleid.apple.com/widget", 1), ("https://idmsa.apple.com/signin", 1), ("https://werbung.example", 0)] { assert_eq!(namen(&liste(&b, rahmen)).len(), n, "{rahmen}"); }
    }

    #[test]
    fn adressen_und_suche() {
        for (u, ja) in [("https://x.de", true), ("http://localhost:8080/a", true), ("http://127.0.0.1", true), ("http://[::1]:3000", true), ("http://app.localhost", true),
                        ("http://x.de", false), ("http://localhost.x.de", false), ("http://127.0.0.1.x.de", false), ("ftp://localhost", false)] { assert_eq!(sicher(u), ja, "{u}"); }
        assert_eq!(ursprung("https://konto.example.com:8443/a?b").as_deref(), Some("https://konto.example.com:8443"));
        assert_eq!(ursprung("https://x@y.de/"), None);
        let l = live();
        let b = [Bestand { live: &l, archiv: HashSet::new() }];
        assert_eq!(suche(&b, "ANDERE", "")["eintraege"][0]["uuid"], hex(6));
        assert_eq!(suche(&b, "Eintrag 6", "https://andere.example/x")["eintraege"][0]["stufe"], 2);
        assert!(suche(&b, " ", "")["eintraege"].as_array().unwrap().is_empty());
    }
}
