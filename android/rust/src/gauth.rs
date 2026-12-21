//! Handy: Zwei-Faktor-Codes aus Google Authenticator übernehmen (Bildschirm „gauth“, Menü der Liste).
//!
//! QR-Codes „Konten übertragen“ kommen von der Kamera (ScanActivity, Modus „qr“, nur `otpauth-migration:`;
//! schon gelesene Codes überspringt die Kamera, damit sie nach dem ersten Code gleich den nächsten sucht) oder aus
//! Bildern. Mehrteilige Exporte werden gesammelt („2 von 3“), die Kamera startet bis zum letzten Teil neu.
//! Zuordnung und Speichern wie am PC: `totp_uebernahme`.

use crate::*;
use crate::totp::{MigArt, MigSammlung, Ziel};
use crate::totp_uebernahme::{self as ue, UPlan};
use slint::ModelRc;
use std::cell::RefCell;

#[derive(Default)]
struct Ga {
    sammlung: MigSammlung,
    plan: UPlan,
    /// gelesene QR-Texte (die Kamera überspringt sie)
    gelesen: Vec<String>,
    /// Ergebnis von Kamera bzw. Bildauswahl gehört hierher
    warte_kamera: bool,
    warte_bild: bool,
    /// „Übernehmen“ trotz fehlender QR-Codes einmal bestätigt
    trotzdem: bool,
}

thread_local! { static GA: RefCell<Option<Ga>> = const { RefCell::new(None) }; }

fn mit<R>(f: impl FnOnce(&mut Ga) -> R) -> Option<R> { GA.with(|g| g.borrow_mut().as_mut().map(f)) }

/// Bildschirm öffnen (leer); der Nutzer startet Kamera oder Bildauswahl.
pub fn oeffnen() {
    if with_st(|s| s.vault.is_none()).unwrap_or(true) { return; }
    GA.with(|g| *g.borrow_mut() = Some(Ga::default()));
    with_st(|s| {
        let w = s.w();
        w.set_ga_error(ss(""));
        w.set_screen(ss("gauth"));
    });
    zeigen();
}

/// Beim Sperren und Abbrechen: alles vergessen (die Geheimnisse liegen nur im Speicher).
pub fn leeren() { GA.with(|g| *g.borrow_mut() = None); }

pub fn abbrechen() {
    leeren();
    with_st(|s| s.w().set_screen(ss("list")));
}

/// Kamera für den nächsten QR-Code starten.
pub fn scannen() {
    let Some((hinweis, extra)) = mit(|g| {
        g.warte_kamera = true;
        g.warte_bild = false;
        let s = &g.sammlung;
        let hinweis = match s.fehlende().first() {
            Some(n) if s.gelesen() > 0 => trf("gaScanNext", &[("n", &n.to_string()), ("total", &s.gesamt().to_string())]),
            _ => tr("gaScanFirst"),
        };
        // Erste Zeile: Präfix, danach die schon gelesenen Codes (überspringen)
        let extra = std::iter::once("otpauth-migration:".to_string()).chain(g.gelesen.iter().cloned()).collect::<Vec<_>>().join("\n");
        (hinweis, extra)
    }) else { return };
    let ok = crate::einlesen::scan_start("qr", &hinweis, "", &extra);
    crate::einlesen::LETZTER_SCAN.with(|l| *l.borrow_mut() = "ga".to_string());
    // Ohne Kamera bleibt der Bildschirm offen (Bilder gehen weiter); der Zustand gilt nur, solange er offen ist.
    if !ok { flash(tr("cameraUnavailable")); }
}

/// Ergebnis der Kamera; `true` = gehörte zur Übernahme.
pub fn kamera_ergebnis(modus: &str, text: Option<String>, fehler: Option<String>) -> bool {
    if modus != "qr" || !mit(|g| std::mem::take(&mut g.warte_kamera)).unwrap_or(false) { return false; }
    if let Some(f) = fehler.filter(|f| !f.is_empty()) { flash(f); return true; }
    let Some(t) = text.filter(|t| !t.is_empty()) else { return true };
    aufnehmen(vec![t]);
    // Mehrteiliger Export: gleich den nächsten QR-Code suchen
    if mit(|g| g.sammlung.gelesen() > 0 && !g.sammlung.vollstaendig()).unwrap_or(false) { scannen(); }
    true
}

/// Bild wählen (Android-Bildauswahl).
pub fn bild() {
    mit(|g| { g.warte_bild = true; g.warte_kamera = false; });
    if with_activity(|env, act| { env.call_method(act, "pickImage", "()V", &[])?; Ok(()) }).is_none() {
        mit(|g| g.warte_bild = false);
        flash(tr("andNoImagePicker"));
    }
}

/// Gewähltes Bild (bzw. `None` = abgebrochen); `true` = gehörte zur Übernahme.
pub fn bild_ergebnis(bytes: Option<&[u8]>) -> bool {
    if !mit(|g| std::mem::take(&mut g.warte_bild)).unwrap_or(false) { return false; }
    let Some(b) = bytes else { return true };
    match crate::sonder::decode_qr_bytes(b) {
        Ok(mut codes) => {
            if !codes.iter().any(|c| totp::is_migration(c)) {
                // Schräge Handyfotos: rxing versuchen
                if let Some(g) = crate::code_lesen::lesen_bild(b).ok().flatten() { codes.push(g.text); }
            }
            if !codes.iter().any(|c| totp::is_migration(c)) { fehler(tr("gaNoQr")); return true; }
            aufnehmen(codes);
        }
        Err(e) => fehler(e),
    }
    true
}

fn fehler(m: String) {
    with_st(|s| s.w().set_ga_error(ss(m)));
}

/// QR-Texte in die Sammlung, Plan neu berechnen.
pub(crate) fn aufnehmen(codes: Vec<String>) {
    let live = with_st(|s| s.vault.as_mut().map(|v| v.entries().0)).flatten().unwrap_or_default();
    let Some(msg) = mit(|g| {
        let (mut neu, mut kaputt) = (0, 0);
        for c in codes.iter().filter(|c| totp::is_migration(c)) {
            match totp::parse_migration(c) {
                Some(t) => { if g.sammlung.add(t) { neu += 1; } if !g.gelesen.contains(c) { g.gelesen.push(c.clone()); } }
                None => kaputt += 1,
            }
        }
        g.plan = ue::plan(g.sammlung.konten(), &live, Some(&g.plan));
        g.trotzdem = false;
        if neu == 0 && kaputt > 0 { tr("gaBroken") } else if neu == 0 { tr("gaAlready") } else { String::new() }
    }) else { return };
    fehler(msg);
    zeigen();
}

/// Liste und Texte aus dem Zustand.
fn zeigen() {
    let Some((rows, info, run, kann)) = mit(|g| {
        let rows: Vec<GaRow> = g.plan.zeilen.iter().map(|z| {
            let status = match &z.ziel {
                Ziel::Neu => tr("gaStNew"),
                Ziel::Eintrag(_, t) => trf("gaStEntry", &[("title", t)]),
                Ziel::Vorhanden(_, t) => trf("gaStExists", &[("title", t)]),
                Ziel::NichtUnterstuetzt if z.konto.art == MigArt::Hotp => tr("gaStHotp"),
                Ziel::NichtUnterstuetzt => tr("gaStUnsupported"),
            };
            GaRow { title: ss(z.konto.anzeige()), status: ss(status), on: z.take && z.moeglich(), enabled: z.moeglich() }
        }).collect();
        let s = &g.sammlung;
        let mut info = vec![];
        if s.gelesen() > 0 {
            if s.vollstaendig() { info.push(trf("gaComplete", &[("n", &s.gesamt().to_string())])); } else {
                let fehlt: Vec<String> = s.fehlende().iter().map(u32::to_string).collect();
                info.push(trf("gaProgress", &[("read", &s.gelesen().to_string()), ("total", &s.gesamt().to_string()), ("missing", &fehlt.join(", "))]));
            }
        }
        if g.plan.hotp() > 0 { info.push(trf("gaHotpNote", &[("n", &g.plan.hotp().to_string())])); }
        let n = g.plan.angehakt();
        (rows, info.join(" "), trf("gaRun", &[("n", &n.to_string())]), n > 0)
    }) else { return };
    with_st(|s| {
        let w = s.w();
        w.set_ga_rows(ModelRc::new(VecModel::from(rows)));
        w.set_ga_info(ss(info));
        w.set_ga_run(ss(run));
        w.set_ga_can_run(kann);
    });
}

pub fn umschalten(i: usize) {
    mit(|g| { let an = !g.plan.zeilen.get(i).is_some_and(|z| z.take); g.plan.setzen(i, an); });
    zeigen();
}

/// Angehakte Konten speichern: neue Zugänge im geöffneten Ordner, sonst den Eintrag ergänzen.
pub fn uebernehmen() {
    // Fehlende QR-Codes: einmal warnen, beim zweiten Tippen übernehmen
    let warnen = mit(|g| {
        if g.sammlung.vollstaendig() || g.trotzdem { return false; }
        g.trotzdem = true;
        true
    }).unwrap_or(false);
    if warnen { fehler(tr("gaIncomplete")); return; }
    let Some(plan) = mit(|g| g.plan.clone()) else { return };
    let r = with_st(|s| {
        let folder = s.cur_folder.clone();
        let v = s.vault.as_mut()?;
        let live = v.entries().0;
        let (ops, neu, erg) = ue::build_ops(&plan, v, &live, &folder);
        Some(v.import_batch(&ops).map(|_| (neu, erg)))
    }).flatten();
    let Some(r) = r else { return };
    match r {
        Ok((neu, erg)) => {
            leeren();
            with_st(|s| s.w().set_screen(ss("list")));
            crate::edit::after_change(Ok(()), Some(trf("gaDone", &[("new", &neu.to_string()), ("upd", &erg.to_string())])));
        }
        Err(e) => { crate::edit::after_change(Err(e), None); }
    }
}

pub fn connect(w: &AppWindow) {
    w.on_ga_open(oeffnen);
    w.on_ga_scan(scannen);
    w.on_ga_image(bild);
    w.on_ga_toggle(|i| umschalten(i.max(0) as usize));
    w.on_ga_apply(uebernehmen);
    w.on_ga_cancel(abbrechen);
}

#[cfg(test)]
pub(crate) fn zustand() -> Option<(u32, u32, usize)> { mit(|g| (g.sammlung.gelesen(), g.sammlung.gesamt(), g.plan.angehakt())) }
#[cfg(test)]
pub(crate) fn wartet_auf_kamera() -> bool { mit(|g| g.warte_kamera).unwrap_or(false) }
