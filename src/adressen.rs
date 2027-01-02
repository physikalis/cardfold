//! Welche Einträge gehören zu einer Seite? Gemeinsam für den Browser-Anschluss am PC und das Ausfüllen auf dem Handy.
//! Neben „URL“ zählen die Zusatzadressen `KP2A_URL`, `KP2A_URL_1` … (Schreibweise von KeePassXC und Keepass2Android).

use crate::import::{base_domain, host_of};
use crate::vault::Entry;
use crate::verweise::feld;

pub const WEITERE: &str = "KP2A_URL";

/// Ist das Feld eine Zusatzadresse?
pub fn ist_weitere(key: &str) -> bool { key.strip_prefix(WEITERE).is_some_and(|r| r.is_empty() || r.starts_with('_')) }

/// Alle Adressen des Eintrags (Feldverweise aufgelöst), „URL“ zuerst.
pub fn adressen(alle: &[Entry], e: &Entry) -> Vec<String> {
    let mut k: Vec<&str> = e.values.keys().map(String::as_str).filter(|k| ist_weitere(k)).collect();
    k.sort();
    std::iter::once("URL").chain(k).map(|k| feld(alle, e, k)).filter(|u| !u.trim().is_empty()).collect()
}

/// Erster freier Feldname für eine weitere Adresse.
pub fn freies_feld(belegt: impl Fn(&str) -> bool) -> String {
    (0u32..).map(|n| if n == 0 { WEITERE.to_string() } else { format!("{WEITERE}_{n}") }).find(|k| !belegt(k)).unwrap()
}

/// Rechner und Port; der Standardport des Schemas zählt nicht.
pub fn rechner(url: &str) -> (String, Option<u16>) {
    let h = host_of(url);
    match h.rsplit_once(':').and_then(|(r, p)| Some((r, p.parse::<u16>().ok()?))) {
        Some((r, p)) => (r.to_string(), Some(p).filter(|p| !matches!(p, 80 | 443))),
        None => (h, None),
    }
}

/// Passt eine gespeicherte Adresse zur Seite (Adresse oder Rechnername)? 2 = gleicher Rechner oder Unterseite der
/// gespeicherten, 1 = gleiche Domain oder anderer Port, 0 = nein. Apps (`androidapp://…`) nur bei genau gleicher Adresse.
pub fn passt(gespeichert: &str, seite: &str) -> u8 {
    // KeePassXC setzt genau gemeinte Adressen in Anführungszeichen.
    let (g, s) = (gespeichert.trim().trim_matches('"'), seite.trim());
    if g.starts_with("androidapp://") || s.starts_with("androidapp://") { return if g == s { 2 } else { 0 }; }
    let ((gr, gp), (sr, sp)) = (rechner(g), rechner(s));
    if gr.is_empty() || sr.is_empty() { return 0; }
    // „github.io“ oder „com.pe“ als Adresse gilt nicht für fremde Seiten darunter.
    let darunter = sr.ends_with(&format!(".{gr}")) && base_domain(&sr) == base_domain(&gr);
    if gr == sr || darunter { return if gp.is_none() || gp == sp { 2 } else { 1 }; }
    (base_domain(&gr) == base_domain(&sr)) as u8
}

/// Gerät im eigenen Netz: private IP-Adresse, einfacher Name („nas“) oder eine Endung, die es im Internet nicht gibt.
pub fn eigenes_netz(url: &str) -> bool {
    let h = rechner(url).0;
    if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() { return ip.is_private() || ip.is_link_local() || ip.is_loopback(); }
    if let Ok(ip) = h.trim_matches(['[', ']']).parse::<std::net::Ipv6Addr>() { return ip.is_loopback() || matches!(ip.segments()[0] & 0xffc0, 0xfe80 | 0xfc00 | 0xfc40 | 0xfc80 | 0xfcc0 | 0xfd00 | 0xfd40 | 0xfd80 | 0xfdc0); }
    !h.is_empty() && (!h.contains('.') || h == "fritz.box" || h.ends_with(".fritz.box") || h == "speedport.ip"
        || [".local", ".lan", ".home", ".internal", ".localdomain", ".home.arpa"].iter().any(|e| h.ends_with(e)))
}

/// Wie `treffer`, aber eine ausdrücklich verschlüsselte Adresse (https) gilt nicht für eine unverschlüsselte Seite.
pub fn treffer_streng(alle: &[Entry], e: &Entry, seite: &str) -> u8 {
    let offen = seite.starts_with("http://");
    adressen(alle, e).iter().filter(|u| !offen || !u.trim().trim_matches('"').to_lowercase().starts_with("https://")).map(|u| passt(u, seite)).max().unwrap_or(0)
}

/// Beste Übereinstimmung über alle Adressen des Eintrags.
pub fn treffer(alle: &[Entry], e: &Entry, seite: &str) -> u8 { adressen(alle, e).iter().map(|u| passt(u, seite)).max().unwrap_or(0) }

#[cfg(test)]
mod tests {
    use super::*;

    fn eintrag(werte: &[(&str, &str)]) -> Entry {
        let jetzt = chrono::NaiveDateTime::default();
        Entry { uuid: "a".into(), type_id: "login".into(), title: "T".into(), values: werte.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), design: None,
            attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: jetzt, modified: jetzt, moved: None, folder: String::new(), protected: Default::default() }
    }

    #[test]
    fn stufen() {
        assert_eq!(passt("https://shop.example.com/login", "https://shop.example.com/x"), 2);
        assert_eq!(passt("https://www.example.com", "https://example.com/"), 2);
        assert_eq!(passt("example.com", "login.example.com"), 2);
        assert_eq!(passt("https://login.example.com", "https://example.com"), 1);
        assert_eq!(passt("\"https://example.com/a\"", "https://example.com/b"), 2);
        assert_eq!(passt("https://a.example.org", "https://example.com"), 0);
        assert_eq!(passt("", "https://example.com"), 0);
        // Ports: der Standardport ist keiner, ein anderer Dienst auf demselben Rechner steht hinten an.
        assert_eq!(passt("https://nas.example.org:443", "https://nas.example.org"), 2);
        assert_eq!(passt("https://nas.example.org", "https://nas.example.org:5001"), 2);
        assert_eq!(passt("https://nas.example.org:5001", "https://nas.example.org:8443"), 1);
        assert_eq!(passt("https://[::1]:8443", "https://[::1]:8443/x"), 2);
        // Fremde Seiten beim selben Anbieter
        assert_eq!(passt("https://eine.github.io", "https://andere.github.io"), 0);
        assert_eq!(passt("github.io", "https://andere.github.io"), 0);
        assert_eq!(passt("com.pe", "https://bank.com.pe"), 0);
        // Apps
        assert_eq!(passt("androidapp://com.x", "https://x.com"), 0);
        assert_eq!(passt("androidapp://com.x", "androidapp://com.x"), 2);
    }

    #[test]
    fn zusatzadressen() {
        let e = eintrag(&[("URL", "https://www.example.de"), ("KP2A_URL_1", "https://www.example-konto.de"), ("KP2A_URL", "androidapp://de.example"), ("KP2A_URLAUB", "https://falsch.example")]);
        assert_eq!(adressen(&[], &e), ["https://www.example.de", "androidapp://de.example", "https://www.example-konto.de"]);
        assert_eq!(treffer(&[], &e, "https://www.example-konto.de/anmelden"), 2);
        assert_eq!(treffer(&[], &e, "androidapp://de.example"), 2);
        assert_eq!(treffer(&[], &e, "https://falsch.example"), 0);
        // https-Einträge gehen nicht von selbst auf die unverschlüsselte Seite, Adressen ohne Angabe und http schon.
        assert_eq!(treffer_streng(&[], &e, "http://www.example.de"), 0);
        assert_eq!(treffer_streng(&[], &e, "https://www.example.de"), 2);
        for u in ["www.example.de", "http://www.example.de"] { assert_eq!(treffer_streng(&[], &eintrag(&[("URL", u)]), "http://www.example.de"), 2); }
        assert_eq!(freies_feld(|k| e.values.contains_key(k)), "KP2A_URL_2");
        assert_eq!(freies_feld(|_| false), "KP2A_URL");
    }

    #[test]
    fn geraete_im_eigenen_netz() {
        for (u, ja) in [("http://192.168.178.1/", true), ("http://10.0.0.5:8080", true), ("http://172.20.1.1", true), ("http://169.254.1.1", true), ("http://fritz.box", true), ("http://nas.fritz.box", true),
                        ("http://nas", true), ("http://drucker.local/x", true), ("http://[fe80::1]/", true), ("http://[fd12:3456::1]:81/", true), ("http://server.home.arpa", true),
                        ("http://example.com", false), ("http://8.8.8.8", false), ("http://172.32.0.1", false), ("http://[2001:db8::1]/", false), ("http://192.168.1.1.example.com", false), ("http://boesefritz.box", false)] {
            assert_eq!(eigenes_netz(u), ja, "{u}");
        }
    }
}
