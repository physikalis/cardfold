//! Kunden- und Mitgliedskarten auf dem Handy:
//! - „Code abspielen“: Code maximal groß auf weißem Grund, Bildschirmhelligkeit auf Maximum
//!   (MainActivity.setBrightness), beim Schließen zurück auf die Systemhelligkeit;
//! - Code einlesen: mit der Kamera (ScanActivity im Modus „code“, Erkennung in `code_lesen` mit rxing) oder
//!   aus einem gewählten Bild; Inhalt und Art werden übernommen, EAN/UPC nur mit stimmender Prüfziffer;
//! - Foto für den Mitgliedsausweis (Anhang „foto.…“).

use crate::*;
use crate::edit::ed_rebuild;
use crate::vault::Entry;
use crate::types::CardType;

/// Kennung der Bildauswahl bzw. des Scans für den Code der Karte (in `Ed::bild_fuer`).
pub const CODE: &str = "CODE";
/// Kennung der Bildauswahl für das Foto des Ausweises.
pub const FOTO: &str = "CODEFOTO";

/// Was „Code abspielen“ zeigt.
#[derive(Clone, Debug, Default)]
pub struct Zeigen { pub format: String, pub wert: String, pub titel: String, pub sub: String, pub name: String, pub nummer: String }

/// Zeigbarer Code einer Kunden- bzw. Mitgliedskarte (Inhalt vorhanden, Art zeichenbar, Prüfziffer stimmt).
pub fn code_of(e: &Entry, t: &CardType) -> Option<Zeigen> {
    if !codekarte::ist_codekarte(&t.id) { return None; }
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    let format = { let f = g("Barcode Format"); if f.is_empty() { "qr".to_string() } else { f } };
    let wert = g("Barcode Value");
    if !codekarte::abspielbar(&format, &wert) { return None; }
    let titel = [g("Issuer"), e.title.trim().to_string()].into_iter().find(|x| !x.is_empty()).unwrap_or_else(|| type_name(t));
    let sub = [g("Product"), if e.title.trim() != titel { e.title.trim().to_string() } else { String::new() }].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    Some(Zeigen { format, wert, titel, sub, name: g("Cardholder"), nummer: g(codekarte::nummer_feld(&t.id)) })
}

pub(crate) fn helligkeit(voll: bool) {
    #[cfg(target_os = "ios")]
    crate::ios::hell(voll);
    with_activity(|env, act| { env.call_method(act, "setBrightness", "(Z)V", &[JValue::Bool(voll as u8)])?; Ok(()) });
}

/// Vollbild öffnen: Bild in Bildpunkten passend zur Fläche des Overlays (android.slint, `cw`).
pub fn code_open() {
    let Some((w, z)) = with_st(|s| Some((s.w(), s.detail.as_ref()?.code.clone()?))).flatten() else { return };
    let size = w.window().size();
    let k = w.window().scale_factor() as f64;
    let (bw, bh) = (size.width as f64, size.height as f64);
    let breite = (bw - 40.0 * k).max(200.0) as u32;
    let hoehe = (bh * 0.55).max(150.0) as u32;
    let Some((svg, hoch)) = codekarte::abspiel_svg(&z.format, &z.wert, breite, hoehe) else { return };
    let b = if z.format == "qr" { hoch } else { breite };
    let Some(buf) = card::rasterize(&svg, b, hoch) else { return };
    w.set_code_img(Image::from_rgba8_premultiplied(buf));
    w.set_code_ratio(hoch as f32 / b as f32);
    w.set_code_title(ss(&z.titel));
    w.set_code_sub(ss(&z.sub));
    w.set_code_name(ss(&z.name));
    w.set_code_number(ss(&z.nummer));
    widget::stand();
    w.set_code_open(true);
    helligkeit(true);
}

pub fn code_close() {
    let Some(w) = with_st(|s| s.w()) else { return };
    let war_offen = w.get_code_open();
    w.set_code_open(false);
    w.set_code_img(Image::default());
    if war_offen { helligkeit(false); }
}

// ---- Einlesen ------------------------------------------------------------------------------------------

/// Kamera für den Code der Karte starten (QR und Strichcodes).
pub fn scannen() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = Some(CODE.to_string()); } });
    let ok = crate::einlesen::scan_start("code", &tr("scanHintCode"), "", "");
    crate::einlesen::LETZTER_SCAN.with(|l| *l.borrow_mut() = "code".to_string());
    if !ok { flash(tr("cameraUnavailable")); }
}

/// Gelesenen Code in den Editor übernehmen; Rückgabe: Hinweistext.
pub fn anwenden(c: &code_lesen::Gelesen) -> String {
    let ok = with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return false };
        let neu = code_lesen::uebernehmen(&mut ed.work, c);
        ed.from_mrz.retain(|k| !neu.contains(k));
        ed.from_chip.retain(|k| !neu.contains(k));
        ed.from_qr.extend(neu);
        ed.dirty = true;
        true
    }).unwrap_or(false);
    if !ok { return String::new(); }
    ed_rebuild(true);
    trf("codeRead", &[("format", strichcode::format_name(c.format))])
}

/// Ergebnis der Kamera im Modus „code“ („Art\nInhalt“).
pub fn kamera_text(text: &str) {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = None; } });
    let msg = anwenden(&code_lesen::zerlegen(text));
    if !msg.is_empty() { flash(msg); }
}

/// Gewähltes Bild: Code lesen und übernehmen.
pub fn aus_bild(bytes: &[u8]) -> String {
    match code_lesen::lesen_bild(bytes) {
        Ok(Some(c)) => anwenden(&c),
        Ok(None) => tr("codeNone"),
        Err(()) => tr("imageUnreadable"),
    }
}

/// Foto für den Ausweis als Anhang „foto.<Endung>“ vormerken (gespeichert wird mit dem Eintrag).
pub fn foto_merken(bytes: Vec<u8>) -> String {
    let ext = match image::guess_format(&bytes) { Ok(image::ImageFormat::Png) => "png", Ok(image::ImageFormat::Jpeg) => "jpg", _ => return tr("imageUnreadable") };
    let name = format!("foto.{ext}");
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| { let l = n.to_lowercase(); !(l.starts_with("foto") || l.starts_with("photo")) });
        ed.pending.push((name.clone(), bytes));
        ed.dirty = true;
    });
    trf("photoAttached", &[("name", &name)])
}

/// Kamerabild (Y-Ebene) im Modus „code“: „Art\nInhalt“ oder None (Kern von `Native.decodeCode`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_decodeCode<'l>(env: JNIEnv<'l>, _c: JClass<'l>, y: JByteArray<'l>, w: jint, h: jint, stride: jint) -> jstring {
    let Ok(bytes) = env.convert_byte_array(&y) else { return std::ptr::null_mut() };
    if w <= 0 || h <= 0 { return std::ptr::null_mut(); }
    match code_lesen::kamerabild(&bytes, w as u32, h as u32, stride.max(w) as u32) {
        Some(s) => env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

pub fn connect(w: &AppWindow) {
    w.on_code_show(code_open);
    w.on_code_close(code_close);
    w.on_ed_code_photo_pick(|| crate::edit::bild_waehlen(FOTO));
    w.set_tx_code_play(ss(tr("codePlay")));
    w.set_tx_code_hint(ss(tr("codePlayHint")));
    w.set_tx_code_bright(ss(tr("codeBrightness")));
    w.set_tx_code_close(ss(tr("codeCloseTap")));
}
