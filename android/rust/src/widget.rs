//! Code einer Karte (QR oder Strichcode) als Widget auf dem Startbildschirm (nur Android).
//!
//! Das Widget muss den Code auch bei gesperrtem Tresor zeigen. Deshalb liegt das fertige Bild unverschlüsselt im
//! App-Speicher: `widget/<token>.png` und `widget/<token>.json` (Eintrag, Tresor, Name). Vor dem Anlegen warnt eine Rückfrage.
//! Nach jedem Entsperren und jeder Änderung gleicht `abgleich` ab: geänderter Code → neues Bild, gelöschte Karte → Bild weg.
//! Welches Widget welches Token zeigt, merkt sich CodeWidget.kt; es löscht auch die Dateien entfernter Widgets.

use crate::types::CardType;
use crate::vault::Entry;
use crate::*;
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};

const ORDNER: &str = "widget";

/// Art und Inhalt des Codes, den die Detailansicht für diesen Eintrag groß zeigt.
fn code(e: &Entry, t: &CardType) -> Option<(String, String)> {
    if let Some(z) = codezeigen::code_of(e, t) { return Some((z.format, z.wert)); }
    sonder::qr_of(e, t).map(|(_, daten)| ("qr".to_string(), daten))
}

fn name(e: &Entry, t: &CardType) -> String {
    if e.title.trim().is_empty() { type_name(t) } else { e.title.trim().to_string() }
}

/// Nur zum Erkennen von Änderungen.
fn marke(format: &str, wert: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (format, wert).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// PNG mit ganzen Bildpunkten je Modul, damit der Code scharf bleibt.
fn bild(format: &str, wert: &str) -> Option<Vec<u8>> {
    let (svg, b, h) = if format.is_empty() || format == "qr" {
        let module = qrcode::QrCode::with_error_correction_level(wert.as_bytes(), qrcode::EcLevel::M).ok()?.width() as u32 + 8;
        let px = module * (800 / module).max(2);
        (sonder::qr_svg(wert, px)?, px, px)
    } else {
        let (svg, h) = codekarte::abspiel_svg(format, wert, 1200, 500)?;
        (svg, 1200, h)
    };
    let buf = card::rasterize(&svg, b, h)?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, buf.as_bytes(), buf.width(), buf.height(), image::ExtendedColorType::Rgba8, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Erst vollständig schreiben, dann umbenennen: Das Widget liest nie eine halbe Datei.
fn schreiben(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, b)?;
    std::fs::rename(&tmp, p)
}

/// Bild und Beschreibung für ein neues Widget ablegen; Rückgabe: Token.
pub(crate) fn vorbereiten(dir: &Path, tresor: &str, e: &Entry, t: &CardType) -> Option<String> {
    let (format, wert) = code(e, t)?;
    let ordner = dir.join(ORDNER);
    std::fs::create_dir_all(&ordner).ok()?;
    let token = format!("{:x}", chrono::Utc::now().timestamp_micros());
    schreiben(&ordner.join(format!("{token}.png")), &bild(&format, &wert)?).ok()?;
    let j = json!({"uuid": e.uuid, "tresor": tresor, "name": name(e, t), "marke": marke(&format, &wert)});
    if schreiben(&ordner.join(format!("{token}.json")), j.to_string().as_bytes()).is_err() { verwerfen(dir, &token); return None; }
    Some(token)
}

pub(crate) fn verwerfen(dir: &Path, token: &str) {
    for x in ["png", "json", "tmp"] { let _ = std::fs::remove_file(dir.join(ORDNER).join(format!("{token}.{x}"))); }
}

/// Vorhandene Widgets an den geöffneten Tresor anpassen; `true`, wenn es welche gibt. Android zeichnet sie dann neu und
/// löscht Bilder, zu denen nie ein Widget angelegt wurde.
pub(crate) fn abgleich(dir: &Path, tresor: &str, live: &[Entry], typ: &dyn Fn(&str) -> CardType) -> bool {
    let Ok(liste) = std::fs::read_dir(dir.join(ORDNER)) else { return false };
    let mut da = false;
    for p in liste.flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
        da = true;
        let Some(alt) = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
        let feld = |k: &str| alt[k].as_str().unwrap_or("").to_string();
        let eintrag = live.iter().find(|e| e.uuid == feld("uuid"));
        // Karte nicht in diesem Tresor: Nur ihr eigener Tresor darf das Bild entfernen.
        if eintrag.is_none() && feld("tresor") != tresor { continue; }
        let inhalt = eintrag.and_then(|e| { let t = typ(&e.type_id); code(e, &t).map(|(f, w)| (name(e, &t), f, w)) });
        let png = p.with_extension("png");
        let soll = match &inhalt {
            Some((n, f, w)) => {
                let m = marke(f, w);
                if (feld("marke") != m || !png.exists()) && !bild(f, w).is_some_and(|b| schreiben(&png, &b).is_ok()) { continue; }
                json!({"uuid": feld("uuid"), "tresor": tresor, "name": n, "marke": m})
            }
            None => {
                let _ = std::fs::remove_file(&png);
                json!({"uuid": feld("uuid"), "tresor": tresor, "name": "", "marke": "", "weg": true})
            }
        };
        if soll != alt { let _ = schreiben(&p, soll.to_string().as_bytes()); }
    }
    da
}

/// Knopf „Als Widget“: erst die Rückfrage, der Code ist danach ohne Entsperren sichtbar.
fn fragen() {
    let wlan = with_st(|s| { let d = s.detail.as_ref()?; Some(d.qr.as_ref()?.1.starts_with("WIFI:")) }).flatten().unwrap_or(false);
    let text = if wlan { format!("{} {}", tr("widgetAskText"), tr("widgetAskWifi")) } else { tr("widgetAskText") };
    edit::ask(tr("widgetAskTitle"), text, tr("widgetCreate"), false, edit::ConfirmAct::Widget);
}

/// Rückfrage bestätigt: Bild ablegen und Android bitten, das Widget anzulegen.
pub(crate) fn anlegen() {
    let Some((dir, token)) = with_st(|s| {
        let v = s.vault.as_mut()?;
        let uuid = s.detail.as_ref()?.uuid.clone();
        let e = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let t = typ(v, &e.type_id);
        Some((s.data_dir.clone(), vorbereiten(&s.data_dir, &v.path.to_string_lossy(), &e, &t)?))
    }).flatten() else { flash(tr("widgetFailed")); return };
    let ok = with_activity(|env, act| {
        let j = env.new_string(&token)?;
        env.call_method(act, "pinWidget", "(Ljava/lang/String;)Z", &[JValue::Object(&j)])?.z()
    }).unwrap_or(false);
    if !ok { verwerfen(&dir, &token); flash(tr("widgetUnsupported")); }
}

pub fn connect(w: &AppWindow) {
    w.set_widget_da(!cfg!(target_os = "ios"));
    w.on_widget_add(fragen);
}
