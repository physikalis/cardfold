//! Einlesen auf dem Handy (Anforderungen 12.9, 14.26–14.29):
//! - QR-Code mit der Kamera (WLAN-Teilen-QR, Empfangs-QR), ScanActivity im Modus „qr“;
//! - MRZ mit der Kamera, offline, ScanActivity im Modus „mrz“ (Erkennung `mrz_lesen`, nur mit stimmenden Prüfziffern);
//! - Pass-Chip per NFC, ScanActivity im Modus „chip“ (Kotlin reicht nur die APDUs durch, BAC/Secure Messaging
//!   in `pass_chip`), nur bei Reisepässen samt Dienst- und Diplomatenpass;
//! - Übernehmen-Bildschirm: erkannte Felder mit Marke „aus MRZ“ bzw. „Chip“, der Nutzer wählt und übernimmt.

use crate::*;
use crate::edit::{ed_rebuild, ed_type};
use crate::mrz_lesen::{self, MrzFormat};
use crate::pass_chip;
use base64::Engine;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quelle { Mrz, Chip }

/// Offener Übernehmen-Bildschirm: Zeilen (Feld, Wert, übernehmen?) und das Lichtbild aus dem Chip.
pub struct Uebernahme {
    pub quelle: Quelle,
    pub zeilen: Vec<(String, String, bool)>,
    /// JPEG aus DG2; beim Speichern als verschlüsselter Anhang „foto.jpg“ abgelegt (wie das Passbild am PC).
    pub foto: Option<Vec<u8>>,
}

/// Name des Anhangs für das Lichtbild aus dem Chip (am PC zeigt die Datenseite Anhänge „foto…“).
pub const FOTO_ANHANG: &str = "foto.jpg";

// ---- Felder aus der MRZ ------------------------------------------------------------------------

// Gemeinsam mit dem PC (Übernahme aus MRZ und Chip): src/mrz_lesen.rs
pub use crate::mrz_lesen::{format_von, mrz_werte};
#[cfg(test)]
use crate::mrz_lesen::geschlecht;

fn jahr() -> u32 { use chrono::Datelike; ablauf::today().year() as u32 }

// ---- Übernehmen-Bildschirm ---------------------------------------------------------------------

/// Bildschirm öffnen: nur Felder, die der Kartentyp kennt; `foto_bild` ist das schon dekodierte Lichtbild.
pub fn oeffnen(quelle: Quelle, format: MrzFormat, zeilen: &[String], foto: Option<Vec<u8>>, foto_bild: Option<Image>, foto_hinweis: String) {
    let werte = mrz_werte(&mrz_lesen::felder(format, &zeilen.iter().map(String::as_str).collect::<Vec<_>>()), format, jahr());
    let ok = with_st(|s| {
        if s.ed.is_none() { return false; }
        let t = ed_type(s);
        let ed = s.ed.as_mut().unwrap();
        let bekannt = |k: &str| t.fields.iter().chain(ed.custom.iter()).any(|f| f.key == k);
        let zeilen_ue: Vec<(String, String, bool)> = werte.iter().filter(|(k, _)| bekannt(k)).map(|(k, v)| (k.to_string(), v.clone(), true)).collect();
        ed.uebernahme = Some(Uebernahme { quelle, zeilen: zeilen_ue, foto });
        let w = s.w();
        w.set_ue_title(ss(tr(if quelle == Quelle::Chip { "ueTitleChip" } else { "ueTitleMrz" })));
        w.set_ue_info(ss(match quelle {
            Quelle::Mrz => trf("ueInfoMrz", &[("format", format.name())]),
            Quelle::Chip => tr("ueInfoChip"),
        }));
        w.set_ue_has_photo(foto_bild.is_some());
        w.set_ue_photo(foto_bild.unwrap_or_default());
        w.set_ue_photo_note(ss(foto_hinweis));
        w.set_ue_mrz(ss(zeilen.join("\n")));
        w.set_ue_tx_apply(ss(tr("ueApply")));
        w.set_ue_tx_cancel(ss(tr("cancel")));
        w.set_ue_tx_hint(ss(tr("ueHint")));
        true
    }).unwrap_or(false);
    if !ok { return; }
    zeigen();
    with_st(|s| s.w().set_screen(ss("einlesen")));
}

/// Zeilen des Bildschirms aus dem Zustand (Bezeichnung, Wert, bisheriger Wert, Marke).
fn zeigen() {
    with_st(|s| {
        let Some(ed) = s.ed.as_ref() else { return };
        let Some(ue) = ed.uebernahme.as_ref() else { return };
        let t = ed_type(s);
        let marke = tr(if ue.quelle == Quelle::Chip { "badgeFromChip" } else { "badgeFromMrz" });
        let rows: Vec<UeRow> = ue.zeilen.iter().map(|(k, v, an)| {
            let f = t.fields.iter().chain(ed.custom.iter()).find(|f| f.key == *k);
            let label = f.map(field_label).unwrap_or_else(|| k.clone());
            let anzeige = |w: &str| match f { Some(f) if f.kind == "select" => option_label(f, w), _ => w.to_string() };
            let alt = ed.work.get(k).unwrap_or("").trim().to_string();
            let old = if alt.is_empty() { String::new() } else if alt == *v { tr("ueSame") } else { trf("ueOld", &[("value", &anzeige(&alt))]) };
            UeRow { key: ss(k), label: ss(label), value: ss(anzeige(v)), old: ss(old), badge: ss(&marke), on: *an }
        }).collect();
        s.w().set_ue_rows(slint::ModelRc::new(VecModel::from(rows)));
    });
}

fn ue_toggle(i: usize) {
    with_st(|s| {
        if let Some(z) = s.ed.as_mut().and_then(|e| e.uebernahme.as_mut()).and_then(|u| u.zeilen.get_mut(i)) { z.2 = !z.2; }
    });
    zeigen();
}

/// Gewählte Felder in den Editor schreiben, Marken setzen, Lichtbild vormerken.
pub fn ue_apply() {
    let msg = with_st(|s| {
        let ed = s.ed.as_mut()?;
        let ue = ed.uebernahme.take()?;
        let mut n = 0;
        for (k, v, an) in &ue.zeilen {
            if !*an { continue; }
            ed.work.set(k, v);
            ed.from_qr.remove(k);
            match ue.quelle {
                Quelle::Mrz => { ed.from_chip.remove(k); ed.from_mrz.insert(k.clone()); }
                Quelle::Chip => { ed.from_mrz.remove(k); ed.from_chip.insert(k.clone()); }
            }
            n += 1;
        }
        if let Some(f) = ue.foto {
            ed.pending.retain(|(name, _)| name != FOTO_ANHANG);
            ed.pending.push((FOTO_ANHANG.to_string(), f));
        }
        ed.dirty = true;
        let ohne_anschrift = ue.quelle == Quelle::Chip && ed.work.type_id == "identity_card" && ed.work.get("Address").is_none();
        s.w().set_screen(ss("editor"));
        let mut m = trf(if ue.quelle == Quelle::Chip { "chipTaken" } else { "mrzTaken" }, &[("n", &n.to_string())]);
        if ohne_anschrift {
            m = format!("{m} {}", tr("chipAddressHint"));
        }
        Some(m)
    }).flatten();
    ed_rebuild(true);
    if let Some(m) = msg { flash(m); }
}

pub fn ue_cancel() {
    with_st(|s| {
        if let Some(ed) = s.ed.as_mut() { ed.uebernahme = None; }
        s.w().set_screen(ss("editor"));
    });
}

// ---- Kamera und Chip starten -------------------------------------------------------------------

/// ScanActivity starten: Modus „qr“, „mrz“ oder „chip“, Hinweistexte, Zusatz (QR: Präfix, Chip: Zugangsdaten).
pub(crate) fn scan_start(modus: &str, hinweis: &str, hinweis2: &str, extra: &str) -> bool {
    // Fehlertext, falls Kamera bzw. NFC fehlt oder die Kamera nicht erlaubt wird
    let fehler = tr(if modus == "chip" { "nfcMissing" } else { "cameraDenied" });
    #[cfg(target_os = "ios")]
    if modus != "chip" {
        let text = if hinweis2.is_empty() { hinweis.to_string() } else { format!("{hinweis}\n{hinweis2}") };
        crate::ios::kamera(modus, &text, extra, &fehler);
        return true;
    }
    #[cfg(target_os = "ios")]
    { crate::ios::chip(hinweis, hinweis2, extra); return true; }
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| {
        let a = [env.new_string(modus)?, env.new_string(hinweis)?, env.new_string(hinweis2)?, env.new_string(extra)?, env.new_string(&fehler)?];
        env.call_method(act, "scanStart", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&a[0]), JValue::Object(&a[1]), JValue::Object(&a[2]), JValue::Object(&a[3]), JValue::Object(&a[4])])?;
        Ok(())
    }).is_some()
}

thread_local! {
    /// Nur für den Oberflächentest am PC: NFC vorhanden (true) bzw. Modus des zuletzt gestarteten Scans.
    pub static NFC_TEST: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
    pub static LETZTER_SCAN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// NFC: 0 = keins, 1 = vorhanden, aber ausgeschaltet, 2 = eingeschaltet.
pub fn nfc_zustand() -> i32 {
    if let Some(v) = NFC_TEST.with(|c| c.get()) { return v; }
    #[cfg(target_os = "ios")]
    return if crate::ios::nfc_da() { 2 } else { 0 };
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| env.call_method(act, "nfcState", "()I", &[])?.i()).unwrap_or(0)
}

pub use crate::pass_chip::chip_moeglich;

fn gestartet(modus: &str, ok: bool) {
    LETZTER_SCAN.with(|l| *l.borrow_mut() = modus.to_string());
    if !ok { flash(tr("cameraUnavailable")); }
}

pub fn mrz_kamera() {
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = None; } });
    let ok = scan_start("mrz", &tr("scanHintMrz"), &tr("scanHintMrz2"), "");
    gestartet("mrz", ok);
}

/// QR-Code eines Felds (WLAN: nur „WIFI:“-Codes) mit der Kamera lesen.
pub fn feld_scannen(key: String) {
    // Kunden- und Mitgliedskarten: QR- und Strichcodes (Modus „code“)
    if key == "Barcode Value" && with_st(|s| s.ed.as_ref().is_some_and(|e| crate::codekarte::ist_codekarte(&e.work.type_id))).unwrap_or(false) {
        crate::codezeigen::scannen();
        return;
    }
    let praefix = if key == "SSID" { "WIFI:" } else if key == crate::totp::KEY_OTP { "otpauth" } else { "" };
    with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = Some(key.clone()); } });
    let ok = scan_start("qr", &tr("scanHintQr"), "", praefix);
    gestartet("qr", ok);
}

/// Zugangsdaten aus dem Editor: Passnummer, Geburtsdatum, Ablaufdatum als „Nummer|JJMMTT|JJMMTT“, sonst die
/// Zugangsnummer (CAN) als „CAN|123456“.
pub fn chip_zugang(work: &vault::Entry) -> Option<String> {
    let get = |k: &str| work.get(k).map(String::from);
    pass_chip::zugang_text(&pass_chip::zugangsfelder(&get))
}

pub fn chip_lesen() {
    match nfc_zustand() {
        // Kein NFC (iPad, iPhone mit kostenlosem Apple-Konto): ein gekoppeltes Handy lesen lassen
        0 => { if with_st(|s| crate::chip_handy::fern_moeglich(s)).unwrap_or(false) { crate::chip_handy::anfragen() } else { flash(tr("nfcMissing")) } return; }
        // NFC aus: gleich die Einstellung öffnen; nach der Rückkehr geht es von selbst weiter (Modus „nfc“).
        1 => {
            flash(tr("nfcOff"));
            if NFC_TEST.with(|c| c.get()).is_none() { with_activity(|env, act| { env.call_method(act, "openNfcSettings", "()V", &[])?; Ok(()) }); }
            return;
        }
        _ => {}
    }
    let Some(zugang) = with_st(|s| s.ed.as_ref().and_then(|e| chip_zugang(&e.work))).flatten() else { flash(tr("chipNeedsMrz")); return };
    let ok = scan_start("chip", &tr("chipHint"), &tr("chipReading"), &zugang);
    gestartet("chip", ok);
}

// ---- Ergebnisse --------------------------------------------------------------------------------

/// Ergebnis der ScanActivity (über MainActivity.nativeCameraResult).
pub fn kamera_ergebnis(modus: &str, text: Option<String>, fehler: Option<String>) {
    // Übernahme aus Google Authenticator (eigener Bildschirm, kein Editor)
    if crate::gauth::kamera_ergebnis(modus, text.clone(), fehler.clone()) { return; }
    // Chip für einen gekoppelten PC gelesen (Anfrage über das Netz): Ergebnis geht dorthin, nicht in den Editor
    if modus == "chip" && crate::chip_handy::scan_ergebnis(text.clone(), fehler.clone()) { return; }
    // Zurück aus der NFC-Einstellung: jetzt an → Chip lesen, sonst Hinweis
    if modus == "nfc" {
        if nfc_zustand() == 2 { chip_lesen() } else { flash(tr("nfcOff")) }
        return;
    }
    if let Some(f) = fehler.filter(|f| !f.is_empty()) { flash(f); return; }
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        with_st(|s| { if let Some(ed) = s.ed.as_mut() { ed.bild_fuer = None; } });
        return;
    };
    match modus {
        "qr" => {
            let Some(key) = with_st(|s| s.ed.as_mut().and_then(|e| e.bild_fuer.take())).flatten() else { return };
            let msg = match edit::qr_anwenden(&key, vec![text]) { Ok(()) => tr("qrScanned"), Err(m) => m };
            ed_rebuild(true);
            flash(msg);
        }
        "code" => crate::codezeigen::kamera_text(&text),
        "mrz" => mrz_text(&text),
        "chip" => chip_json(&text),
        _ => {}
    }
}

/// MRZ-Zeilen aus der Kamera (durch Zeilenumbruch getrennt); Prüfziffern werden hier nochmals geprüft.
pub fn mrz_text(text: &str) {
    let zeilen: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    match format_von(&zeilen) {
        Some(f) => oeffnen(Quelle::Mrz, f, &zeilen, None, None, String::new()),
        None => flash(tr("mrzNotFound")),
    }
}

/// Ergebnis des Chips als JSON (siehe `chip_ergebnis_json`).
pub fn chip_json(text: &str) {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(text) else { flash(tr("chipErrData")); return };
    if let Some(k) = j.get("error").and_then(|e| e.as_str()) {
        let detail = j.get("detail").and_then(|d| d.as_str()).unwrap_or("");
        log::warn!("Chip: {k} {detail}");
        flash(tr(k));
        return;
    }
    let zeilen: Vec<String> = j.get("mrz").and_then(|m| m.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let Some(format) = format_von(&zeilen) else { flash(tr("chipErrData")); return };
    let foto = j.get("foto").and_then(|f| f.as_str()).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).filter(|b| !b.is_empty());
    let art = j.get("art").and_then(|a| a.as_str()).unwrap_or("");
    let (foto, bild, hinweis) = match (foto, art) {
        (Some(b), "jpeg") => match image::load_from_memory(&b) {
            Ok(i) => {
                let rgba = i.to_rgba8();
                let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
                (Some(b), Some(Image::from_rgba8(buf)), tr("chipPhotoSaved"))
            }
            Err(_) => (None, None, tr("chipPhotoBroken")),
        },
        // JPEG 2000 (viele Pässe): rein in Rust dekodieren und als JPEG ablegen, damit jedes Gerät es anzeigen kann
        (Some(b), "jp2") => match jp2_zu_jpeg(&b) {
            Some((jpeg, rgba)) => {
                let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height());
                (Some(jpeg), Some(Image::from_rgba8(buf)), tr("chipPhotoSaved"))
            }
            None => (None, None, tr("chipPhotoJp2")),
        },
        _ => (None, None, trf("chipPhotoMissing", &[("detail", j.get("fotoFehler").and_then(|d| d.as_str()).unwrap_or(""))])),
    };
    oeffnen(Quelle::Chip, format, &zeilen, foto, bild, hinweis);
}

/// Lichtbild im Format JPEG 2000 (DG2) in JPEG umwandeln; Graustufen und RGB, Alphakanal wird verworfen.
pub fn jp2_zu_jpeg(daten: &[u8]) -> Option<(Vec<u8>, image::RgbaImage)> {
    use hayro_jpeg2000::{ColorSpace, DecodeSettings, DecoderContext, Image as J2};
    let bild = J2::new(daten, &DecodeSettings::default()).map_err(|e| log::warn!("JPEG 2000: {e:?}")).ok()?;
    let (w, h, alpha) = (bild.width(), bild.height(), bild.has_alpha());
    let kanaele = match bild.color_space() {
        ColorSpace::Gray => 1,
        ColorSpace::RGB => 3,
        ColorSpace::Icc { num_channels, .. } | ColorSpace::Unknown { num_channels } if *num_channels == 1 || *num_channels == 3 => *num_channels as usize,
        cs => { log::warn!("JPEG 2000: Farbraum {cs:?} nicht unterstützt"); return None; }
    };
    let mut ctx = DecoderContext::default();
    let roh = bild.decode(&mut ctx).map_err(|e| log::warn!("JPEG 2000: {e:?}")).ok()?.data_u8().ok()?;
    let schritt = kanaele + alpha as usize;
    if w == 0 || h == 0 || roh.len() != w as usize * h as usize * schritt { return None; }
    let mut rgba = image::RgbaImage::new(w, h);
    for (px, q) in rgba.pixels_mut().zip(roh.chunks_exact(schritt)) {
        *px = if kanaele == 1 { image::Rgba([q[0], q[0], q[0], 255]) } else { image::Rgba([q[0], q[1], q[2], 255]) };
    }
    let mut jpeg = Vec::new();
    image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)).ok()?;
    Some((jpeg, rgba))
}

/// Ergebnis von `pass_chip::lies_pass` als JSON für den Weg über Kotlin zurück in die Oberfläche.
pub fn chip_ergebnis_json(r: Result<pass_chip::ChipDaten, pass_chip::ChipFehler>) -> String { pass_chip::ergebnis_json(r) }

// ---- JNI ---------------------------------------------------------------------------------------

/// IsoDep des Android-NFC-Stapels als Kartenleser: jede APDU über `IsoDep.transceive(byte[])`.
struct IsoDepLeser<'a, 'l> { env: &'a mut JNIEnv<'l>, tag: &'a JObject<'l> }

impl pass_chip::Kartenleser for IsoDepLeser<'_, '_> {
    fn uebertragen(&mut self, apdu: &[u8]) -> Result<Vec<u8>, String> {
        let arr = self.env.byte_array_from_slice(apdu).map_err(|e| e.to_string())?;
        let r = self.env.call_method(self.tag, "transceive", "([B)[B", &[JValue::Object(&arr)]);
        let _ = self.env.delete_local_ref(arr);
        if self.env.exception_check().unwrap_or(false) {
            let _ = self.env.exception_clear();
            return Err("transceive".into());
        }
        let obj = r.and_then(|v| v.l()).map_err(|e| e.to_string())?;
        if obj.is_null() { return Err(tr("andChipEmptyReply")); }
        let arr = JByteArray::from(obj);
        let out = self.env.convert_byte_array(&arr).map_err(|e| e.to_string());
        let _ = self.env.delete_local_ref(arr);
        out
    }
}

/// Chip lesen (läuft im NFC-Faden der ScanActivity): `zugang` = „Nummer|JJMMTT|JJMMTT“ oder „CAN|123456“; Antwort JSON.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_readChip<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, tag: JObject<'l>, zugang: JString<'l>) -> jstring {
    let z = jstr(&mut env, &zugang).unwrap_or_default();
    let out = {
        let t0 = Instant::now();
        let mut leser = IsoDepLeser { env: &mut env, tag: &tag };
        let r = pass_chip::lies_zugang(&mut leser, &z);
        log::info!("Chip gelesen in {} ms: {}", t0.elapsed().as_millis(), match &r { Ok(d) => format!("DG1 {} Zeilen, Foto {:?}", d.mrz.len(), d.foto.as_ref().map(|f| (f.art, f.daten.len()))), Err(e) => e.to_string() });
        log::info!("Chip-Ablauf: {}", pass_chip::DIAGNOSE.lock().map(|d| d.clone()).unwrap_or_default());
        chip_ergebnis_json(r)
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Laufende Kamerasuche ohne Kotlin (iPhone und iPad): dieselben Modi und Filter wie `ScanActivity.decode`.
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub struct Suche { pub modus: String, praefix: String, gesehen: Vec<String> }

#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
impl Suche {
    /// `extra`: im Modus „qr“ der verlangte Anfang des Codes, in weiteren Zeilen schon gelesene Codes.
    pub fn neu(modus: &str, extra: &str) -> Suche {
        if modus == "mrz" { mrz_folge_neu(); }
        let mut z = extra.split('\n');
        let praefix = z.next().unwrap_or("").to_lowercase();
        Suche { modus: modus.into(), praefix, gesehen: z.filter(|c| !c.is_empty()).map(String::from).collect() }
    }

    /// Ein Kamerabild (Helligkeitsebene); `None` = weitersuchen.
    pub fn bild(&self, y: &[u8], w: u32, h: u32, stride: u32) -> Option<String> {
        if w == 0 || h == 0 || stride < w || y.len() < stride as usize * (h as usize - 1) + w as usize { return None; }
        let qr = || sync_android::decode_qr(y, w as usize, h as usize, stride as usize);
        match self.modus.as_str() {
            "mrz" => mrz_kamerabild(y, w, h, stride),
            "code" => crate::code_lesen::kamerabild(y, w, h, stride),
            "qr" => qr().filter(|t| t.to_lowercase().starts_with(&self.praefix) && !self.gesehen.contains(t)),
            _ => qr().filter(|t| t.starts_with("cardfold-pair:")),
        }
    }
}

static MRZ_LESER: Mutex<Option<mrz_lesen::MrzLeser>> = Mutex::new(None);

/// Ein Kamerabild der MRZ-Folge auswerten (Kern von `Native.readMrz`): Zeilen, sobald die Folge sicher ist.
pub fn mrz_kamerabild(y: &[u8], w: u32, h: u32, stride: u32) -> Option<String> {
    let mut l = MRZ_LESER.lock().ok()?;
    l.get_or_insert_with(mrz_lesen::MrzLeser::new).bild(y, w, h, stride).map(|t| t.zeilen.join("\n"))
}

pub fn mrz_folge_neu() {
    if let Ok(mut l) = MRZ_LESER.lock() { *l = Some(mrz_lesen::MrzLeser::new()); }
}

/// MRZ-Kamerafolge neu beginnen (beim Öffnen der ScanActivity).
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_resetMrz<'l>(_env: JNIEnv<'l>, _c: JClass<'l>) { mrz_folge_neu(); }

/// Ein Kamerabild (Y-Ebene): MRZ-Zeilen (durch „\n“ getrennt), sobald mehrere Bilder übereinstimmen und alle
/// Prüfziffern stimmen; sonst null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_readMrz<'l>(env: JNIEnv<'l>, _c: JClass<'l>, y: JByteArray<'l>, w: jint, h: jint, stride: jint) -> jstring {
    let Ok(bytes) = env.convert_byte_array(&y) else { return std::ptr::null_mut() };
    match mrz_kamerabild(&bytes, w as u32, h as u32, stride as u32) {
        Some(t) => env.new_string(t).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// Ergebnis der ScanActivity in den Modi „qr“, „mrz“ und „chip“.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeCameraResult<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, modus: JString<'l>, text: JString<'l>, error: JString<'l>) {
    let (m, t, e) = (jstr(&mut env, &modus).unwrap_or_default(), jstr(&mut env, &text), jstr(&mut env, &error));
    let _ = slint::invoke_from_event_loop(move || kamera_ergebnis(&m, t, e));
}

pub fn connect(w: &AppWindow) {
    w.on_ed_mrz_camera(mrz_kamera);
    w.on_ed_chip(chip_lesen);
    w.on_chipwait_cancel(crate::chip_handy::abbrechen);
    w.on_ue_toggle(|i| ue_toggle(i.max(0) as usize));
    w.on_ue_apply(ue_apply);
    w.on_ue_cancel(ue_cancel);
    w.set_tx_mrz_camera(ss(tr("mrzCamera")));
    w.set_tx_mrz_photo(ss(tr("mrzFromPhoto")));
    w.set_tx_chip(ss(tr("chipRead")));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// QR-Code als Helligkeitsebene 1280 × 720 mit Zeilenabstand 1344, wie sie die Kamera liefert.
    fn qr_bild(text: &str) -> Vec<u8> {
        let code = qrcode::QrCode::new(text.as_bytes()).unwrap();
        let (n, farben) = (code.width(), code.to_colors());
        let m = 560 / n;
        let mut y = vec![235u8; 1344 * 720];
        for (i, f) in farben.iter().enumerate() {
            if *f != qrcode::Color::Dark { continue; }
            for a in 0..m { for b in 0..m { y[(80 + (i / n) * m + a) * 1344 + 360 + (i % n) * m + b] = 20; } }
        }
        y
    }

    #[test]
    fn kamerasuche_filtert_wie_kotlin() {
        let lies = |modus: &str, extra: &str, text: &str| Suche::neu(modus, extra).bild(&qr_bild(text), 1280, 720, 1344);
        assert_eq!(lies("qr", "", "hallo welt").as_deref(), Some("hallo welt"));
        assert_eq!(lies("qr", "WIFI:", "wifi:S:Test;;").as_deref(), Some("wifi:S:Test;;"));
        assert_eq!(lies("qr", "WIFI:", "https://example.com"), None);
        // schon gelesene Codes überspringen (mehrteiliger Export aus Google Authenticator)
        assert_eq!(lies("qr", "otpauth-migration:\notpauth-migration://a", "otpauth-migration://a"), None);
        assert_eq!(lies("qr", "otpauth-migration:\notpauth-migration://a", "otpauth-migration://b").as_deref(), Some("otpauth-migration://b"));
        assert_eq!(lies("pair", "", "cardfold-pair:1:123456:47120:192.0.2.5").as_deref(), Some("cardfold-pair:1:123456:47120:192.0.2.5"));
        assert_eq!(lies("pair", "", "hallo"), None);
        // zu kurzer Puffer oder falscher Zeilenabstand: kein Absturz
        assert_eq!(Suche::neu("qr", "").bild(&[0; 10], 1280, 720, 1344), None);
        assert_eq!(Suche::neu("qr", "").bild(&[0; 10], 1280, 720, 10), None);
    }

    /// Kamerafolge wie auf dem Handy: Y-Ebene 1280 × 720 mit Zeilenabstand 1344 (Polster je Zeile wie bei
    /// vielen Kamera-HALs), synthetische Datenseite mit den BSI-Musterdaten (ERIKA MUSTERMANN, auch Poster für die virtuelle Kamera) leicht versetzt und verrauscht.
    #[test]
    fn mrz_kamerafolge_y_ebene() {
        let pfad = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/mrz/Poster Reisepass Muster (synthetisch).png");
        let foto = image::open(pfad).expect("Musterfoto").to_luma8();
        let foto = image::imageops::resize(&foto, 1000, 1000 * foto.height() / foto.width(), image::imageops::FilterType::Triangle);
        let (w, h, stride) = (1280u32, 720u32, 1344u32);
        mrz_folge_neu();
        let mut ergebnis = None;
        for bild in 0..6u32 {
            let mut y = vec![90u8; (stride * h) as usize];
            let (dx, dy) = (130 + bild * 3, 20 + bild * 2);
            for (x, yy, p) in foto.enumerate_pixels() {
                let (tx, ty) = (x + dx, yy + dy);
                if tx < w && ty < h {
                    let rausch = ((x * 7 + yy * 13 + bild * 31) % 9) as i32 - 4;
                    y[(ty * stride + tx) as usize] = (p.0[0] as i32 + rausch).clamp(0, 255) as u8;
                }
            }
            if let Some(t) = mrz_kamerabild(&y, w, h, stride) { ergebnis = Some((bild, t)); break; }
        }
        let (bild, text) = ergebnis.expect("MRZ in der Kamerafolge nicht erkannt");
        assert!(bild >= 1, "Folge meldet schon nach einem Bild");
        assert_eq!(text, "P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<\nC01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4");
        let zeilen: Vec<String> = text.lines().map(String::from).collect();
        assert_eq!(format_von(&zeilen), Some(MrzFormat::Td3));
    }

    /// Deutscher Personalausweis: Geschlecht steht weder auf der Karte noch in der MRZ („<“) – kein „divers“.
    #[test]
    fn personalausweis_ohne_geschlecht() {
        let z = ["IDD<<T220001293<<<<<<<<<<<<<<<", "6408125<2010315D<<<<<<<<<<<<<4", "MUSTERMANN<<ERIKA<<<<<<<<<<<<<"];
        let w = mrz_werte(&mrz_lesen::felder(MrzFormat::Td1, &z), MrzFormat::Td1, 2026);
        assert!(w.iter().all(|(k, _)| *k != "Sex"), "{w:?}");
        assert_eq!((geschlecht("F"), geschlecht("M"), geschlecht("X"), geschlecht("")), ("W", "M", "X", ""));
    }

    #[test]
    fn chip_bei_paessen_und_ausweisen() {
        assert!(chip_moeglich("passport", Some("passport")));
        assert!(chip_moeglich("passport", Some("service_passport")));
        assert!(chip_moeglich("passport", Some("diplomatic_passport")));
        assert!(chip_moeglich("passport", None));
        assert!(!chip_moeglich("passport", Some("child_passport")));
        assert!(chip_moeglich("identity_card", Some("id_card")));
        assert!(chip_moeglich("identity_card", None));
        assert!(chip_moeglich("identity_card", Some("residence_permit")));
        assert!(chip_moeglich("identity_card", Some("passport")));
        assert!(!chip_moeglich("identity_card", Some("driving_licence")));
        assert!(!chip_moeglich("identity_card", Some("other")));
        assert!(!chip_moeglich("visa", None));
    }

    #[test]
    fn jpeg2000_lichtbild_wird_jpeg() {
        let pfad = |n: &str| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdaten").join(n);
        for (datei, grau) in [("Lichtbild Muster.jp2", false), ("Lichtbild Muster grau.j2k", true)] {
            let (jpeg, rgba) = jp2_zu_jpeg(&std::fs::read(pfad(datei)).unwrap()).unwrap_or_else(|| panic!("{datei} nicht dekodiert"));
            assert_eq!((rgba.width(), rgba.height()), (120, 160), "{datei}");
            assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "{datei}: kein JPEG");
            let p = rgba.get_pixel(100, 10).0;
            if grau { assert!(p[0] == p[1] && p[1] == p[2], "{datei}: {p:?}"); }
            else { assert!(p[0] > 150 && p[2] < 140, "{datei}: Farben vertauscht? {p:?}"); }
        }
        assert!(jp2_zu_jpeg(b"kein Bild").is_none());
    }

    #[test]
    fn chip_json_hin_und_zurueck() {
        let j = chip_ergebnis_json(Err(pass_chip::ChipFehler::Zugang));
        assert!(j.contains("chipErrAccess"));
        let d = pass_chip::ChipDaten { mrz: vec!["A".into()], foto: Some(pass_chip::Gesichtsbild { art: pass_chip::BildArt::Jpeg2000, daten: vec![1, 2] }), foto_fehler: None };
        let v: serde_json::Value = serde_json::from_str(&chip_ergebnis_json(Ok(d))).unwrap();
        assert_eq!(v["art"], "jp2");
        assert_eq!(v["foto"], "AQI=");
    }
}
