//! Zwei-Faktor-Codes aus Google Authenticator übernehmen (PC und Handy gemeinsam).
//!
//! Ablauf: QR-Codes „Konten übertragen“ lesen (Kamera bzw. Bilddatei) → [`totp::MigSammlung`] → [`plan`] ordnet
//! jedes Konto einem vorhandenen Eintrag (gleiche Domain bzw. gleicher Aussteller, passender Benutzername) oder
//! einem neuen Zugang zu → der Nutzer hakt an → [`build_ops`] schreibt das Feld `otp` (KeePassXC-Format).
//! Zählerbasierte Konten (HOTP) und MD5 werden erkannt und gemeldet, aber nicht übernommen.

use crate::totp::{self, Kandidat, MigArt, MigKonto, Ziel};
use crate::vault::{Entry, ImportOp, Vault};

/// Ein Konto der Übernahme mit Ziel und Haken.
#[derive(Clone, Debug)]
pub struct UZeile { pub konto: MigKonto, pub ziel: Ziel, pub take: bool }

impl UZeile {
    /// Lässt sich übernehmen (neuer Zugang oder Ergänzung eines Eintrags).
    pub fn moeglich(&self) -> bool { matches!(self.ziel, Ziel::Neu | Ziel::Eintrag(..)) }
}

#[derive(Clone, Debug, Default)]
pub struct UPlan { pub zeilen: Vec<UZeile> }

impl UPlan {
    pub fn angehakt(&self) -> usize { self.zeilen.iter().filter(|z| z.take && z.moeglich()).count() }
    pub fn hotp(&self) -> usize { self.zeilen.iter().filter(|z| z.konto.art == MigArt::Hotp).count() }
    pub fn nicht_unterstuetzt(&self) -> usize { self.zeilen.iter().filter(|z| z.ziel == Ziel::NichtUnterstuetzt).count() }
    pub fn vorhanden(&self) -> usize { self.zeilen.iter().filter(|z| matches!(z.ziel, Ziel::Vorhanden(..))).count() }
    pub fn neu(&self) -> usize { self.zeilen.iter().filter(|z| z.ziel == Ziel::Neu).count() }
    pub fn ergaenzt(&self) -> usize { self.zeilen.iter().filter(|z| matches!(z.ziel, Ziel::Eintrag(..))).count() }

    /// Haken setzen; nur bei Konten, die sich übernehmen lassen.
    pub fn setzen(&mut self, i: usize, an: bool) {
        if let Some(z) = self.zeilen.get_mut(i) { if z.moeglich() { z.take = an; } }
    }
    pub fn alle(&mut self, an: bool) { for z in self.zeilen.iter_mut() { if z.moeglich() { z.take = an; } } }
}

/// Einträge des Tresors als mögliche Ziele (Titel, Adresse, Benutzername, vorhandener Code).
pub fn kandidaten(live: &[Entry]) -> Vec<Kandidat> {
    live.iter().filter(|e| !e.in_trash).map(|e| Kandidat {
        uuid: e.uuid.clone(),
        title: e.title.clone(),
        url: e.get("URL").unwrap_or("").to_string(),
        user: e.get("UserName").unwrap_or("").to_string(),
        otp: totp::from_values(&e.values),
    }).collect()
}

/// Ziele bestimmen; ein Eintrag bekommt höchstens ein Konto. `vorher` = bisheriger Plan (Haken bleiben erhalten,
/// wenn weitere QR-Codes dazukommen).
pub fn plan(konten: Vec<MigKonto>, live: &[Entry], vorher: Option<&UPlan>) -> UPlan {
    let kand = kandidaten(live);
    let mut belegt: Vec<String> = vec![];
    let zeilen = konten.into_iter().map(|k| {
        let ziel = totp::ziel_fuer(&k, &kand, &belegt);
        if let Ziel::Eintrag(u, _) = &ziel { belegt.push(u.clone()); }
        let alt = vorher.and_then(|p| p.zeilen.iter().find(|z| z.konto.secret == k.secret && z.konto.art == k.art));
        let take = matches!(ziel, Ziel::Neu | Ziel::Eintrag(..)) && alt.is_none_or(|z| z.take);
        UZeile { konto: k, ziel, take }
    }).collect();
    UPlan { zeilen }
}

/// Titel eines neuen Zugangs: Aussteller, sonst der Kontoname.
pub fn titel(k: &MigKonto) -> String {
    if !k.issuer.trim().is_empty() { k.issuer.trim().to_string() } else if !k.name.trim().is_empty() { k.name.trim().to_string() } else { "Zwei-Faktor".into() }
}

/// Änderungen für den Tresor: (Vorgänge, neu angelegt, ergänzt).
pub fn build_ops(plan: &UPlan, v: &mut Vault, live: &[Entry], folder: &str) -> (Vec<ImportOp>, usize, usize) {
    let mut ops = vec![];
    let (mut neu, mut ergaenzt) = (0, 0);
    for z in plan.zeilen.iter().filter(|z| z.take) {
        let Some(uri) = z.konto.uri() else { continue };
        match &z.ziel {
            Ziel::Neu => {
                let mut e = v.new_entry("login");
                e.title = titel(&z.konto);
                if !z.konto.name.is_empty() { e.set("UserName", &z.konto.name); }
                e.set(totp::KEY_OTP, &uri);
                e.folder = folder.to_string();
                ops.push(ImportOp { entry: e, write: true, snapshot: false, old_passwords: vec![] });
                neu += 1;
            }
            Ziel::Eintrag(uuid, _) => {
                let Some(mut e) = live.iter().find(|e| &e.uuid == uuid).cloned() else { continue };
                // Nie einen vorhandenen Code überschreiben
                if totp::from_values(&e.values).is_some() || e.values.keys().any(|k| totp::is_otp_key(k) && !e.values[k].trim().is_empty()) { continue; }
                e.set(totp::KEY_OTP, &uri);
                ops.push(ImportOp { entry: e, write: true, snapshot: true, old_passwords: vec![] });
                ergaenzt += 1;
            }
            _ => {}
        }
    }
    (ops, neu, ergaenzt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::totp::{migration_uri, parse_migration, Algo, MigSammlung};

    fn konto(secret: &[u8], name: &str, issuer: &str, art: MigArt) -> MigKonto {
        MigKonto { secret: secret.to_vec(), name: name.into(), issuer: issuer.into(), algo: Some(Algo::Sha1), digits: 6, art, counter: 0 }
    }

    /// Ganzer Weg mit erfundenen Daten: Export in zwei QR-Codes → Plan → Tresor; Eintrag ergänzt, neuer Zugang,
    /// HOTP gemeldet, nichts überschrieben, Geheimnis geschützt gespeichert.
    #[test]
    fn uebernahme_in_den_tresor() {
        let dir = std::env::temp_dir().join(format!("cf-ga-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("t.kdbx");
        let mut v = Vault::create(&p, "pw", "T").unwrap();
        let mut bank = v.new_entry("login");
        bank.title = "Beispielbank Online".into();
        bank.set("URL", "https://www.beispielbank.de/login");
        bank.set("UserName", "erika");
        v.upsert(&bank).unwrap();
        let mut shop = v.new_entry("login");
        shop.title = "Musterladen".into();
        shop.set("URL", "https://musterladen.example");
        shop.set("otp", "otpauth://totp/Musterladen?secret=MFRGGZDFMZTWQ2LK&issuer=Musterladen");
        v.upsert(&shop).unwrap();

        let a = konto(b"12345678901234567890", "erika@beispiel.de", "Beispielbank", MigArt::Totp);
        let b = konto(b"abcdefghij", "erika", "Musterladen", MigArt::Totp);
        let c = konto(b"erfundenes-geheimnis", "erika.musterfrau", "Neuportal", MigArt::Totp);
        let d = konto(b"zaehler-geheimnis!", "x", "Altdienst", MigArt::Hotp);
        let mut s = MigSammlung::default();
        s.add(parse_migration(&migration_uri(&[a.clone(), b.clone()], 2, 0, 9)).unwrap());
        s.add(parse_migration(&migration_uri(&[c.clone(), d.clone()], 2, 1, 9)).unwrap());
        assert!(s.vollstaendig());

        let (live, _) = v.entries();
        let mut pl = plan(s.konten(), &live, None);
        assert_eq!(pl.zeilen.len(), 4);
        assert!(matches!(&pl.zeilen[0].ziel, Ziel::Eintrag(u, _) if *u == bank.uuid));
        assert!(matches!(&pl.zeilen[1].ziel, Ziel::Vorhanden(u, _) if *u == shop.uuid), "gleiches Geheimnis schon im Tresor");
        assert_eq!(pl.zeilen[2].ziel, Ziel::Neu);
        assert_eq!(pl.zeilen[3].ziel, Ziel::NichtUnterstuetzt);
        assert_eq!((pl.angehakt(), pl.hotp(), pl.vorhanden()), (2, 1, 1));
        pl.setzen(3, true);
        assert_eq!(pl.angehakt(), 2, "HOTP lässt sich nicht anhaken");
        // Haken bleiben beim Neuberechnen
        pl.setzen(2, false);
        let pl2 = plan(s.konten(), &live, Some(&pl));
        assert!(!pl2.zeilen[2].take && pl2.zeilen[0].take);
        pl.setzen(2, true);

        let (ops, neu, erg) = build_ops(&pl, &mut v, &live, "");
        assert_eq!((neu, erg), (1, 1));
        v.import_batch(&ops).unwrap();
        let (live, _) = v.entries();
        let bank2 = live.iter().find(|e| e.uuid == bank.uuid).unwrap();
        assert_eq!(totp::from_values(&bank2.values).unwrap().code_at(59), "287082");
        assert_eq!(bank2.get("UserName"), Some("erika"));
        let neu = live.iter().find(|e| e.title == "Neuportal").expect("neuer Zugang fehlt");
        assert_eq!(neu.type_id, "login");
        assert_eq!(neu.get("UserName"), Some("erika.musterfrau"));
        assert!(neu.get("otp").unwrap().starts_with("otpauth://totp/Neuportal:erika.musterfrau?secret="));
        let shop2 = live.iter().find(|e| e.uuid == shop.uuid).unwrap();
        assert_eq!(shop2.get("otp"), Some("otpauth://totp/Musterladen?secret=MFRGGZDFMZTWQ2LK&issuer=Musterladen"));
        drop(v);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
