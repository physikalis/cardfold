//! Code einer Karte (QR oder Strichcode) als Widget auf dem Startbildschirm.
//!
//! Das Widget muss den Code auch bei gesperrtem Tresor zeigen. Deshalb liegt das fertige Bild unverschlüsselt im
//! App-Speicher: `widget/<token>.png` und `widget/<token>.json` (Eintrag, Tresor, Name). Vor dem Anlegen warnt eine Rückfrage.
//! Nach jedem Entsperren und jeder Änderung gleicht `abgleich` ab: geänderter Code → neues Bild, gelöschte Karte → Bild weg.
//! Welches Widget welches Token zeigt, merkt sich CodeWidget.kt; es löscht auch die Dateien entfernter Widgets.
//! Auf iPhone und iPad liegt der Ordner in der App-Gruppe. Apps können dort kein Widget ablegen und erfahren nicht, wenn
//! eins entfernt wird: Man fügt es selbst hinzu, und derselbe Knopf löscht das Bild wieder (`ios/widget`).

use crate::types::CardType;
use crate::vault::Entry;
use crate::*;
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};

const ORDNER: &str = "widget";

/// Ordner, unter dem `widget/` liegt.
pub(crate) fn ablage(daten: &Path) -> PathBuf {
    #[cfg(target_os = "ios")]
    if let Some(g) = ios::widget_ordner() { return g; }
    daten.to_path_buf()
}

/// Kennung des Tresors. Auf iPhone und iPad nur der Dateiname: Der Ordner der App heißt dort nach jeder Aktualisierung anders.
pub(crate) fn tresor(pfad: &Path) -> String {
    if cfg!(target_os = "ios") { pfad.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { pfad.to_string_lossy().into_owned() }
}

/// Token der Bilder, die zu diesem Eintrag schon abgelegt sind.
pub(crate) fn abgelegt(dir: &Path, uuid: &str) -> Vec<String> {
    let Ok(liste) = std::fs::read_dir(dir.join(ORDNER)) else { return vec![] };
    liste.flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).is_some_and(|j| j["uuid"] == uuid))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect()
}

/// iPhone und iPad: Knopf unter dem großen Code auf „anlegen“ oder „entfernen“ stellen.
pub(crate) fn stand() {
    if !cfg!(target_os = "ios") { return; }
    let _ = slint::invoke_from_event_loop(|| { with_st(|s| {
        let da = s.detail.as_ref().is_some_and(|d| !abgelegt(&ablage(&s.data_dir), &d.uuid).is_empty());
        s.w().set_widget_schon(da);
    }); });
}

/// iPhone und iPad: Bild der offenen Karte löschen; das Widget zeigt danach nur noch den Hinweis.
fn entfernen() {
    with_st(|s| if let Some(d) = s.detail.as_ref() {
        let dir = ablage(&s.data_dir);
        for t in abgelegt(&dir, &d.uuid) { verwerfen(&dir, &t); }
    });
    call_void("refreshWidgets");
    stand();
    flash(tr("widgetRemovedIos"));
}

/// Art und Inhalt des Codes, den die Detailansicht für diesen Eintrag groß zeigt.
fn code(e: &Entry, t: &CardType) -> Option<(String, String)> {
    if let Some(z) = codezeigen::code_of(e, t) { return Some((z.format, z.wert)); }
    sonder::qr_of(e, t).map(|(_, daten)| ("qr".to_string(), daten))
}

fn name(e: &Entry, t: &CardType) -> String {
    if e.title.trim().is_empty() { type_name(t) } else { e.title.trim().to_string() }
}

/// Höchste Bildfläche in Bildpunkten. iOS verwirft ein Widget ganz, wenn ein Bild darin zu groß ist (iPad Air:
/// höchstens 422840 Bildpunkte, gemessen am 29.12.2026) und zeigt dann nur graue Balken. Android hat keine solche Grenze.
const FLAECHE: u32 = if cfg!(target_os = "ios") { FLAECHE_IOS } else { u32::MAX };
const FLAECHE_IOS: u32 = 240_000;

/// Nur zum Erkennen von Änderungen. Die Bildfläche gehört dazu, damit alte, zu große Bilder ersetzt werden.
fn marke(format: &str, wert: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (format, wert).hash(&mut h);
    if FLAECHE != u32::MAX { FLAECHE.hash(&mut h); }
    format!("{:016x}", h.finish())
}

/// PNG mit ganzen Bildpunkten je Modul, damit der Code scharf bleibt.
fn bild(format: &str, wert: &str) -> Option<Vec<u8>> { bild_bis(format, wert, FLAECHE) }

/// Wie [`bild`], höchstens `flaeche` Bildpunkte groß.
fn bild_bis(format: &str, wert: &str, flaeche: u32) -> Option<Vec<u8>> {
    let (svg, b, h) = if format.is_empty() || format == "qr" {
        let module = qrcode::QrCode::with_error_correction_level(wert.as_bytes(), qrcode::EcLevel::M).ok()?.width() as u32 + 8;
        let px = module * (flaeche.isqrt().min(800) / module).max(2);
        (sonder::qr_svg(wert, px)?, px, px)
    } else {
        let (mut b, mut hoechstens) = (1200, 500);
        let (mut svg, mut h) = codekarte::abspiel_svg(format, wert, b, hoechstens)?;
        while b * h > flaeche && b > 200 {
            (b, hoechstens) = (b * 9 / 10, hoechstens * 9 / 10);
            (svg, h) = codekarte::abspiel_svg(format, wert, b, hoechstens)?;
        }
        (svg, b, h)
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
        // Nur der eigene Tresor ändert das Bild. Ein anderer mit derselben Karte (Sicherung, zweite Kopie) darf es erst
        // übernehmen, wenn es den eigenen nicht mehr gibt.
        if feld("tresor") != tresor && (eintrag.is_none() || datenort::config_dir().join(feld("tresor")).is_file()) { continue; }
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

/// Tresor vom Gerät entfernt: Bilder seiner Karten löschen; `true`, wenn es welche gab.
pub(crate) fn tresor_entfernt(dir: &Path, tresor: &str) -> bool {
    let mut da = false;
    for p in std::fs::read_dir(dir.join(ORDNER)).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
        let Some(alt) = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
        if alt["tresor"] != tresor { continue; }
        da = true;
        let _ = std::fs::remove_file(p.with_extension("png"));
        let _ = schreiben(&p, json!({"uuid": alt["uuid"], "tresor": tresor, "name": "", "marke": "", "weg": true}).to_string().as_bytes());
    }
    da
}

/// Knopf „Als Widget“: erst die Rückfrage, der Code ist danach ohne Entsperren sichtbar.
fn fragen() {
    let wlan = with_st(|s| { let d = s.detail.as_ref()?; Some(d.qr.as_ref()?.1.starts_with("WIFI:")) }).flatten().unwrap_or(false);
    let text = if wlan { format!("{} {}", tr("widgetAskText"), tr("widgetAskWifi")) } else { tr("widgetAskText") };
    let text = if cfg!(target_os = "ios") { format!("{text}\n\n{}", tr("widgetHowIos")) } else { text };
    edit::ask(tr("widgetAskTitle"), text, tr("widgetCreate"), false, edit::ConfirmAct::Widget);
}

/// Rückfrage bestätigt: Bild ablegen und Android bitten, das Widget anzulegen.
pub(crate) fn anlegen() {
    let Some((dir, token)) = with_st(|s| {
        let v = s.vault.as_mut()?;
        let uuid = s.detail.as_ref()?.uuid.clone();
        let e = v.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let t = typ(v, &e.type_id);
        let dir = ablage(&s.data_dir);
        let token = vorbereiten(&dir, &tresor(&v.path), &e, &t)?;
        Some((dir, token))
    }).flatten() else { flash(tr("widgetFailed")); return };
    if cfg!(target_os = "ios") { call_void("refreshWidgets"); stand(); flash(tr("widgetReadyIos")); return; }
    let ok = with_activity(|env, act| {
        let j = env.new_string(&token)?;
        env.call_method(act, "pinWidget", "(Ljava/lang/String;)Z", &[JValue::Object(&j)])?.z()
    }).unwrap_or(false);
    if !ok { verwerfen(&dir, &token); flash(tr("widgetUnsupported")); }
}

pub fn connect(w: &AppWindow) {
    #[cfg(target_os = "ios")]
    w.set_widget_da(ios::widget_ordner().is_some());
    #[cfg(not(target_os = "ios"))]
    w.set_widget_da(true);
    w.on_widget_remove(entfernen);
    w.on_widget_add(fragen);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zu große Bilder zeigt iOS gar nicht; kleiner gezeichnet muss jeder Code lesbar bleiben.
    #[test]
    fn ios_bilder_bleiben_klein_und_lesbar() {
        let wlan = format!("WIFI:T:WPA;S:Musternetz mit einem recht langen Namen;P:{};;", "k".repeat(63));
        for (format, wert) in [("", "4006381333931"), ("qr", wlan.as_str()), ("ean13", "4006381333931"), ("code128", "TSV-M-2026-0471-ABCDEFGH"), ("code39", "M20260471")] {
            let png = bild_bis(format, wert, FLAECHE_IOS).unwrap_or_else(|| panic!("{format}: kein Bild"));
            let b = image::load_from_memory(&png).unwrap();
            assert!(b.width() * b.height() <= FLAECHE_IOS, "{format}: {}×{}", b.width(), b.height());
            let g = crate::code_lesen::lesen_bild(&png).unwrap().unwrap_or_else(|| panic!("{format}: nicht lesbar"));
            assert!(format!("{g:?}").contains(wert), "{format}: {g:?}");
        }
    }
}
