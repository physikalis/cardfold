//! KeePass-Eigenheiten, die Cardfold beim Anzeigen, Kopieren, Auto-Type und für den Browser-Anschluss
//! auflöst, ohne den gespeicherten Rohtext zu ändern:
//!
//! * Feldverweise `{REF:<F>@<S>:<Wert>}` (F = gesuchtes Feld T/U/P/A/N/I, S = Suchfeld T/U/P/A/N/I/O),
//! * Platzhalter `{TITLE}`, `{USERNAME}`, `{PASSWORD}`, `{URL}`, `{NOTES}`, `{S:<Name>}`,
//! * Passkeys von KeePassXC (Felder `KPEX_PASSKEY_*`).
//!
//! Gemeinsam für PC, Handy und Leser (dort per `#[path]` eingebunden).

use crate::vault::Entry;
use std::collections::HashMap;

/// Höchstens so viele Verweise hintereinander (KeePass: 12; Ketten länger als das sind fast immer Fehler).
pub const MAX_TIEFE: usize = 10;

/// Was beim Auflösen eines Textes geschah.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bericht {
    /// Titel der Einträge, auf die ein `{REF:…}` zeigt (ohne Doppelte, in Reihenfolge).
    pub ziele: Vec<String>,
    /// Enthielt der Text einen Platzhalter für ein Feld desselben Eintrags?
    pub eigene: bool,
    /// Ziel fehlt, Zyklus oder zu tief verschachtelt: der betroffene Teil bleibt als Rohtext stehen.
    pub fehler: bool,
}

impl Bericht {
    pub fn ist_verweis(&self) -> bool { !self.ziele.is_empty() || self.eigene || self.fehler }

    /// Hinweis für Anzeige und Editor („Verweis (KeePass): angezeigt wird der Wert aus „Hauptkonto““).
    /// `t`/`tf` übersetzen (Schlüssel refBroken, refSelf, refTo, quoteOpen, quoteClose).
    pub fn text(&self, t: &dyn Fn(&str) -> String, tf: &dyn Fn(&str, &[(&str, &str)]) -> String) -> String {
        if self.fehler { return t("refBroken"); }
        if self.ziele.is_empty() { return t("refSelf"); }
        let (a, z) = (t("quoteOpen"), t("quoteClose"));
        let ziele = self.ziele.iter().map(|x| format!("{a}{x}{z}")).collect::<Vec<_>>().join(" → ");
        tf("refTo", &[("target", &ziele)])
    }
}

/// Feldschlüssel zum Kennbuchstaben eines Verweises.
fn feld_von(c: char) -> Option<&'static str> {
    Some(match c.to_ascii_uppercase() {
        'T' => "Title", 'U' => "UserName", 'P' => "Password", 'A' => "URL", 'N' => "Notes", 'I' => "\u{0}uuid", _ => return None,
    })
}

const STANDARD: [&str; 5] = ["Title", "UserName", "Password", "URL", "Notes"];

/// UUID eines Eintrags wie in KeePass: 32 Hexzeichen, groß.
pub fn uuid_hex(e: &Entry) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(&e.uuid).map(|b| b.iter().map(|x| format!("{x:02X}")).collect()).unwrap_or_default()
}

/// Rohwert eines Feldes ("Title" steht beim Eintrag gesondert); Feldnamen wie bei KeePass notfalls ohne Groß-/Kleinschreibung.
fn roh<'a>(e: &'a Entry, key: &str) -> Option<&'a str> {
    if key == "Title" { return Some(&e.title); }
    e.values.get(key).map(String::as_str)
        .or_else(|| e.values.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str()))
}

/// Ziel eines Verweises suchen. Suche nach UUID exakt; sonst zuerst gleicher Wert, dann enthaltener Wert (ohne Groß-/Kleinschreibung).
fn suche<'a>(alle: &'a [Entry], s: char, wert: &str) -> Option<&'a Entry> {
    let w = wert.to_lowercase();
    if s.eq_ignore_ascii_case(&'I') {
        let w = w.replace('-', "");
        return alle.iter().find(|e| uuid_hex(e).eq_ignore_ascii_case(&w));
    }
    let werte = |e: &'a Entry| -> Vec<&'a str> {
        if s.eq_ignore_ascii_case(&'O') {
            e.values.iter().filter(|(k, _)| !STANDARD.contains(&k.as_str()) && !crate::types::INTERNAL_KEYS.contains(&k.as_str()) && !ist_passkey_feld(k))
                .map(|(_, v)| v.as_str()).collect()
        } else {
            feld_von(s).and_then(|k| roh(e, k)).into_iter().collect()
        }
    };
    if w.is_empty() { return None; }
    alle.iter().find(|e| werte(e).iter().any(|v| v.to_lowercase() == w))
        .or_else(|| alle.iter().find(|e| werte(e).iter().any(|v| v.to_lowercase().contains(&w))))
}

struct Lauf<'a> {
    alle: &'a [Entry],
    /// (Eintrag, Feld), die gerade aufgelöst werden: Zyklenschutz.
    stapel: Vec<(String, String)>,
    bericht: Bericht,
}

impl<'a> Lauf<'a> {
    /// Feld `key` von `e` aufgelöst; None bei Zyklus/Tiefe.
    fn feld(&mut self, e: &Entry, key: &str) -> Option<String> {
        if key == "\u{0}uuid" { return Some(uuid_hex(e)); }
        let schluessel = (e.uuid.clone(), key.to_lowercase());
        if self.stapel.contains(&schluessel) || self.stapel.len() >= MAX_TIEFE { return None; }
        let r = roh(e, key).unwrap_or("").to_string();
        self.stapel.push(schluessel);
        let out = self.text(e, &r);
        self.stapel.pop();
        Some(out)
    }

    fn text(&mut self, e: &Entry, text: &str) -> String {
        if !text.contains('{') { return text.to_string(); }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(a) = rest.find('{') {
            out.push_str(&rest[..a]);
            let nach = &rest[a + 1..];
            let Some(z) = nach.find('}') else { out.push_str(&rest[a..]); return out };
            let tok = &nach[..z];
            let ganz = &rest[a..a + z + 2];
            rest = &nach[z + 1..];
            match self.token(e, tok) {
                Some(v) => out.push_str(&v),
                None => out.push_str(ganz),
            }
        }
        out.push_str(rest);
        out
    }

    /// Ein Platzhalter ohne Klammern; None = so stehen lassen (unbekannt, kaputt oder Zyklus).
    fn token(&mut self, e: &Entry, tok: &str) -> Option<String> {
        let up = tok.to_uppercase();
        let eigen = match up.as_str() {
            "TITLE" => Some("Title"), "USERNAME" => Some("UserName"), "PASSWORD" => Some("Password"), "URL" => Some("URL"), "NOTES" => Some("Notes"),
            _ => None,
        };
        if let Some(k) = eigen {
            self.bericht.eigene = true;
            let v = self.feld(e, k);
            if v.is_none() { self.bericht.fehler = true; }
            return v;
        }
        if up.starts_with("S:") {
            self.bericht.eigene = true;
            let name = &tok[2..];
            if roh(e, name).is_none() { return Some(String::new()); } // wie KeePass: fehlendes Feld = leer
            let v = self.feld(e, name);
            if v.is_none() { self.bericht.fehler = true; }
            return v;
        }
        if up.starts_with("REF:") {
            // REF:<F>@<S>:<Wert>
            let b = tok[4..].as_bytes();
            let ok = b.len() >= 4 && b[1] == b'@' && b[3] == b':';
            let (f, s) = if ok { (b[0] as char, b[2] as char) } else { ('?', '?') };
            let (Some(fk), true) = (feld_von(f), ok && (feld_von(s).is_some() || s.eq_ignore_ascii_case(&'O'))) else { self.bericht.fehler = true; return None };
            let wert = &tok[8..];
            let Some(ziel) = suche(self.alle, s, wert) else { self.bericht.fehler = true; return None };
            let titel = if ziel.title.trim().is_empty() { "?".to_string() } else { ziel.title.clone() };
            if !self.bericht.ziele.contains(&titel) { self.bericht.ziele.push(titel); }
            let ziel = ziel.clone();
            let v = self.feld(&ziel, fk);
            if v.is_none() { self.bericht.fehler = true; }
            return v;
        }
        None
    }
}

/// Text im Zusammenhang des Eintrags `e` auflösen (`alle` = Einträge des Tresors, in denen Verweise gesucht werden).
pub fn aufloesen(alle: &[Entry], e: &Entry, text: &str) -> String { aufloesen_mit_bericht(alle, e, text).0 }

pub fn aufloesen_mit_bericht(alle: &[Entry], e: &Entry, text: &str) -> (String, Bericht) {
    if !text.contains('{') { return (text.to_string(), Bericht::default()); }
    let mut l = Lauf { alle, stapel: vec![], bericht: Bericht::default() };
    let out = l.text(e, text);
    (out, l.bericht)
}

/// Aufgelöster Wert eines Feldes ("Title", "UserName", … oder eigener Feldname); leer, wenn es fehlt.
pub fn feld(alle: &[Entry], e: &Entry, key: &str) -> String {
    let r = roh(e, key).unwrap_or("");
    if !r.contains('{') { return r.to_string(); }
    let mut l = Lauf { alle, stapel: vec![(e.uuid.clone(), key.to_lowercase())], bericht: Bericht::default() };
    l.text(e, r)
}

/// Kopie des Eintrags mit aufgelöstem Titel und aufgelösten Werten (für Anzeige und Kopieren) und je Feld der Bericht
/// (nur Felder, die einen Verweis oder Platzhalter enthielten; der Titel unter "Title").
pub fn aufgeloest(alle: &[Entry], e: &Entry) -> (Entry, HashMap<String, Bericht>) {
    let mut out = e.clone();
    let mut berichte = HashMap::new();
    let keys: Vec<String> = std::iter::once("Title".to_string()).chain(e.values.keys().cloned()).collect();
    for k in keys {
        if crate::types::INTERNAL_KEYS.contains(&k.as_str()) || ist_passkey_feld(&k) { continue; }
        let r = roh(e, &k).unwrap_or("");
        if !r.contains('{') { continue; }
        let mut l = Lauf { alle, stapel: vec![(e.uuid.clone(), k.to_lowercase())], bericht: Bericht::default() };
        let v = l.text(e, r);
        if !l.bericht.ist_verweis() { continue; }
        if k == "Title" { out.title = v; } else { out.values.insert(k.clone(), v); }
        berichte.insert(k, l.bericht);
    }
    (out, berichte)
}

/// Besteht der Rohwert von `key` nur aus einem Feldverweis `{REF:…}`, das endgültige Ziel (Eintrag, Feld) über die ganze
/// Kette. Damit ändert der Browser-Anschluss wie KeePassXC das Original, statt den Verweis zu überschreiben.
pub fn verweis_ziel(alle: &[Entry], e: &Entry, key: &str) -> Option<(Entry, String)> {
    let mut cur = e.clone();
    let mut k = key.to_string();
    for _ in 0..MAX_TIEFE {
        let r = roh(&cur, &k).unwrap_or("").trim();
        let tok = r.strip_prefix('{').and_then(|x| x.strip_suffix('}')).filter(|x| !x.contains('{') && !x.contains('}'));
        let Some(tok) = tok.filter(|x| x.len() > 8 && x.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("REF:"))) else {
            return (cur.uuid != e.uuid).then_some((cur, k));
        };
        let b = tok[4..].as_bytes();
        if !(b[1] == b'@' && b[3] == b':') { return None; }
        let (f, s) = (b[0] as char, b[2] as char);
        let fk = feld_von(f).filter(|x| !x.starts_with('\u{0}'))?;
        if feld_von(s).is_none() && !s.eq_ignore_ascii_case(&'O') { return None; }
        cur = suche(alle, s, &tok[8..])?.clone();
        k = fk.to_string();
    }
    None
}

/// Wert eines Feldes von außen setzen (Browser-Anschluss, Autofill): Steht im Feld nur ein Verweis, bekommt das Original
/// den neuen Wert. `geaendert` sammelt die zu speichernden Einträge (der Eintrag selbst steht zuerst darin).
pub fn setzen(alle: &[Entry], e: &Entry, key: &str, wert: &str, geaendert: &mut Vec<Entry>) {
    if geaendert.is_empty() { geaendert.push(e.clone()); }
    let (ziel, k) = verweis_ziel(alle, e, key).unwrap_or_else(|| (e.clone(), key.to_string()));
    let i = geaendert.iter().position(|x| x.uuid == ziel.uuid).unwrap_or_else(|| { geaendert.push(ziel); geaendert.len() - 1 });
    if k == "Title" { geaendert[i].title = wert.to_string(); } else { geaendert[i].set(&k, wert); }
}

// ---- Passkeys (KeePassXC ≥ 2.7.7) ---------------------------------------------------------------

pub const PASSKEY_PRAEFIX: &str = "KPEX_PASSKEY_";
pub const PASSKEY_BENUTZER: &str = "KPEX_PASSKEY_USERNAME";
pub const PASSKEY_RP: &str = "KPEX_PASSKEY_RELYING_PARTY";
/// Privater Schlüssel: nie anzeigen, nie kopieren, beim Speichern unverändert lassen.
pub const PASSKEY_SCHLUESSEL: &str = "KPEX_PASSKEY_PRIVATE_KEY_PEM";

/// Felder der Passkey-Ablage: erscheinen nicht als Zusatzfelder (Anzeige als eine lesbare Zeile), bleiben aber erhalten.
pub fn ist_passkey_feld(key: &str) -> bool { key.starts_with(PASSKEY_PRAEFIX) }

/// Passkey eines Eintrags: (Relying Party, Benutzer). Erkannt am privaten Schlüssel oder an der Relying Party.
pub fn passkey(e: &Entry) -> Option<(String, String)> {
    let get = |k: &str| e.values.get(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let rp = get(PASSKEY_RP);
    if rp.is_none() && get(PASSKEY_SCHLUESSEL).is_none() { return None; }
    let user = get(PASSKEY_BENUTZER).or_else(|| get("UserName")).unwrap_or_default();
    Some((rp.unwrap_or_default(), user))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDateTime;

    fn eintrag(uuid_byte: u8, titel: &str, felder: &[(&str, &str)]) -> Entry {
        use base64::Engine;
        let uuid = base64::engine::general_purpose::STANDARD.encode([uuid_byte; 16]);
        Entry { uuid, type_id: "login".into(), title: titel.into(), values: felder.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
                design: None, attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: NaiveDateTime::default(),
                modified: NaiveDateTime::default(), moved: None, folder: String::new(), protected: Default::default() }
    }

    fn tresor() -> Vec<Entry> {
        vec![
            eintrag(0xAB, "Hauptkonto", &[("UserName", "erika.musterfrau"), ("Password", "Geheim-123"), ("URL", "https://bank.example"),
                                         ("Notes", "Hinweis"), ("Kundennummer", "K-4711")]),
            eintrag(0x01, "Zweitzugang", &[("UserName", "{REF:U@I:ABABABABABABABABABABABABABABABAB}"), ("Password", "{REF:P@T:Hauptkonto}")]),
            eintrag(0x02, "Kette", &[("Password", "{REF:P@T:Zweitzugang}"), ("UserName", "{REF:U@A:bank.example}")]),
            eintrag(0x03, "Zyklus A", &[("Password", "{REF:P@T:Zyklus B}")]),
            eintrag(0x04, "Zyklus B", &[("Password", "{REF:P@T:Zyklus A}")]),
            eintrag(0x05, "Selbst", &[("UserName", "erika"), ("Password", "{USERNAME}-{S:PIN}-{TITLE}"), ("PIN", "1234"), ("URL", "https://x/?u={username}")]),
        ]
    }

    fn e<'a>(t: &'a [Entry], titel: &str) -> &'a Entry { t.iter().find(|x| x.title == titel).unwrap() }

    #[test]
    fn verweis_ueber_uuid_und_titel() {
        let t = tresor();
        let z = e(&t, "Zweitzugang");
        assert_eq!(feld(&t, z, "UserName"), "erika.musterfrau");
        assert_eq!(feld(&t, z, "Password"), "Geheim-123");
        // Kleinbuchstaben in der UUID und Bindestriche gehen auch
        let x = eintrag(9, "x", &[("UserName", "{REF:U@I:abababab-abab-abab-abab-abababababab}")]);
        assert_eq!(feld(&t, &x, "UserName"), "erika.musterfrau");
    }

    #[test]
    fn alle_feldarten() {
        let t = tresor();
        let x = eintrag(9, "x", &[("Notes", "{REF:T@U:erika.musterfrau}|{REF:A@P:Geheim-123}|{REF:N@T:hauptkonto}|{REF:I@T:Hauptkonto}|{REF:U@O:K-4711}")]);
        assert_eq!(feld(&t, &x, "Notes"), "Hauptkonto|https://bank.example|Hinweis|ABABABABABABABABABABABABABABABAB|erika.musterfrau");
        // Textsuche: zuerst gleicher Wert, sonst enthaltener
        let y = eintrag(9, "y", &[("UserName", "{REF:U@A:bank.example}")]);
        assert_eq!(feld(&t, &y, "UserName"), "erika.musterfrau");
    }

    #[test]
    fn kette_rekursiv() {
        let t = tresor();
        assert_eq!(feld(&t, e(&t, "Kette"), "Password"), "Geheim-123");
        let (v, b) = aufloesen_mit_bericht(&t, e(&t, "Kette"), "{REF:P@T:Zweitzugang}");
        assert_eq!(v, "Geheim-123");
        assert_eq!(b.ziele, vec!["Zweitzugang".to_string(), "Hauptkonto".to_string()]);
        assert!(!b.fehler);
    }

    #[test]
    fn zyklus_bleibt_rohtext() {
        let t = tresor();
        let (v, b) = aufloesen_mit_bericht(&t, e(&t, "Zyklus A"), "{REF:P@T:Zyklus B}");
        assert!(v.contains("{REF:P@T:"), "{v}");
        assert!(b.fehler);
        // Selbstbezug
        let s = eintrag(7, "s", &[("Password", "{PASSWORD}")]);
        assert_eq!(feld(&[s.clone()], &s, "Password"), "{PASSWORD}");
    }

    #[test]
    fn fehlendes_ziel_und_unsinn() {
        let t = tresor();
        let x = eintrag(9, "x", &[]);
        let (v, b) = aufloesen_mit_bericht(&t, &x, "a{REF:P@T:Gibt es nicht}b");
        assert_eq!(v, "a{REF:P@T:Gibt es nicht}b");
        assert!(b.fehler && b.ziele.is_empty());
        assert_eq!(aufloesen(&t, &x, "{REF:Q@T:x}{REF:P}{TAB}{ offen"), "{REF:Q@T:x}{REF:P}{TAB}{ offen");
        assert_eq!(aufloesen(&t, &x, "ohne Klammern"), "ohne Klammern");
    }

    #[test]
    fn platzhalter_im_eintrag() {
        let t = tresor();
        let s = e(&t, "Selbst");
        assert_eq!(feld(&t, s, "Password"), "erika-1234-Selbst");
        assert_eq!(feld(&t, s, "URL"), "https://x/?u=erika");
        assert_eq!(aufloesen(&t, s, "{S:Fehlt}x"), "x");
    }

    #[test]
    fn tiefe_begrenzt() {
        let mut t = vec![eintrag(0, "E0", &[("Password", "ende")])];
        for i in 1..30u8 { t.push(eintrag(i, &format!("E{i}"), &[("Password", &format!("{{REF:P@T:E{}}}", i - 1))])); }
        let tief = t.last().unwrap().clone();
        let v = feld(&t, &tief, "Password");
        assert!(v.contains("{REF:"), "zu tiefe Kette bleibt stehen: {v}");
        let flach = t[5].clone();
        assert_eq!(feld(&t, &flach, "Password"), "ende");
    }

    #[test]
    fn eintrag_aufgeloest() {
        let t = tresor();
        let (a, b) = aufgeloest(&t, e(&t, "Zweitzugang"));
        assert_eq!(a.get("UserName"), Some("erika.musterfrau"));
        assert_eq!(a.get("Password"), Some("Geheim-123"));
        assert_eq!(b["Password"].ziele, vec!["Hauptkonto".to_string()]);
        // Rohtext im Original unverändert
        assert_eq!(e(&t, "Zweitzugang").get("Password"), Some("{REF:P@T:Hauptkonto}"));
        // ohne Verweise: kein Bericht
        assert!(aufgeloest(&t, e(&t, "Hauptkonto")).1.is_empty());
    }

    #[test]
    fn passkey_erkennen() {
        let p = eintrag(3, "Beispiel", &[(PASSKEY_RP, "example.com"), (PASSKEY_BENUTZER, "erika"), (PASSKEY_SCHLUESSEL, "-----BEGIN PRIVATE KEY-----\nabc"),
                                          ("KPEX_PASSKEY_CREDENTIAL_ID", "xyz"), ("KPEX_PASSKEY_USER_HANDLE", "h")]);
        assert_eq!(passkey(&p), Some(("example.com".into(), "erika".into())));
        assert!(ist_passkey_feld(PASSKEY_SCHLUESSEL) && ist_passkey_feld("KPEX_PASSKEY_USER_HANDLE") && !ist_passkey_feld("UserName"));
        assert_eq!(passkey(&eintrag(4, "x", &[("UserName", "a")])), None);
        // Schlüssel ohne Relying Party: trotzdem Passkey, Benutzer aus dem Standardfeld
        assert_eq!(passkey(&eintrag(4, "x", &[(PASSKEY_SCHLUESSEL, "k"), ("UserName", "a")])), Some((String::new(), "a".into())));
    }
    #[test]
    fn ziel_eines_verweises() {
        let t = tresor();
        // Kette Kette → Zweitzugang → Hauptkonto: geändert wird das Original
        let (z, k) = verweis_ziel(&t, e(&t, "Kette"), "Password").unwrap();
        assert_eq!((z.title.as_str(), k.as_str()), ("Hauptkonto", "Password"));
        let (z, k) = verweis_ziel(&t, e(&t, "Zweitzugang"), "UserName").unwrap();
        assert_eq!((z.title.as_str(), k.as_str()), ("Hauptkonto", "UserName"));
        // kein reiner Verweis, kaputtes Ziel oder Zyklus: kein Ziel
        assert!(verweis_ziel(&t, e(&t, "Hauptkonto"), "Password").is_none());
        assert!(verweis_ziel(&t, e(&t, "Selbst"), "Password").is_none());
        let x = eintrag(9, "x", &[("Password", "{REF:P@T:Gibt es nicht}"), ("UserName", "a{REF:U@T:Hauptkonto}")]);
        assert!(verweis_ziel(&t, &x, "Password").is_none());
        assert!(verweis_ziel(&t, &x, "UserName").is_none());
        assert!(verweis_ziel(&t, e(&t, "Zyklus A"), "Password").is_none());
    }

    #[test]
    fn setzen_aendert_das_original() {
        let t = tresor();
        let mut g = vec![];
        setzen(&t, e(&t, "Zweitzugang"), "Password", "Neu-456", &mut g);
        setzen(&t, e(&t, "Zweitzugang"), "UserName", "erika.neu", &mut g);
        setzen(&t, e(&t, "Zweitzugang"), "Notes", "Notiz", &mut g);
        assert_eq!(g.len(), 2, "Eintrag selbst und Original, je einmal");
        assert_eq!(g[0].get("Password"), Some("{REF:P@T:Hauptkonto}"), "Verweis bleibt");
        assert_eq!(g[0].get("Notes"), Some("Notiz"));
        assert_eq!((g[1].title.as_str(), g[1].get("Password"), g[1].get("UserName")), ("Hauptkonto", Some("Neu-456"), Some("erika.neu")));
        // ohne Verweis: nur der Eintrag selbst
        let mut g = vec![];
        setzen(&t, e(&t, "Hauptkonto"), "Password", "x", &mut g);
        assert_eq!((g.len(), g[0].get("Password")), (1, Some("x")));
    }

}
