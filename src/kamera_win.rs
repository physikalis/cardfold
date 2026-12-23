//! Windows: Laptop- bzw. USB-Kamera zum Lesen von QR-Codes (Google-Authenticator-Export vom Handybildschirm).
//!
//! Media Foundation (Bestandteil von Windows, keine weitere Bibliothek): Quellleser im Synchronbetrieb, Ausgabe
//! RGB32. Ein Faden liest Bilder und legt das jeweils neueste als Graustufenbild und als kleine, gespiegelte
//! Vorschau ab; ein zweiter Faden sucht im neuesten Graustufenbild nach QR-Codes. Bilder bleiben nur im
//! Arbeitsspeicher und werden beim Beenden verworfen. Infrarotkameras (Windows Hello) werden übergangen.

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use windows::core::PWSTR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED};

/// Größte Seitenlänge der Vorschau (Pixel).
const VORSCHAU: usize = 480;

/// Kleine Vorschau (RGBA, gespiegelt wie ein Spiegel, damit das Ausrichten leichtfällt).
pub struct Vorschau { pub rgba: Vec<u8>, pub breite: u32, pub hoehe: u32 }

#[derive(Default)]
struct Grau { px: Vec<u8>, breite: usize, hoehe: usize, nr: u64 }

pub struct Kamera {
    stopp: Arc<AtomicBool>,
    vorschau: Arc<Mutex<Option<Vorschau>>>,
    codes: mpsc::Receiver<Vec<String>>,
    fehler: Arc<Mutex<Option<String>>>,
}

impl Kamera {
    /// Startet die erste Kamera, die keine Infrarotkamera ist. Fehler (keine Kamera, Kamerazugriff in den
    /// Windows-Datenschutzeinstellungen gesperrt) kommen über [`Kamera::fehler`], sobald der Lesefaden sie bemerkt.
    pub fn start() -> Kamera {
        let stopp = Arc::new(AtomicBool::new(false));
        let vorschau = Arc::new(Mutex::new(None));
        let fehler = Arc::new(Mutex::new(None));
        let grau = Arc::new(Mutex::new(Grau::default()));
        let (tx, rx) = mpsc::channel();
        {
            let (stopp, vorschau, fehler, grau) = (stopp.clone(), vorschau.clone(), fehler.clone(), grau.clone());
            std::thread::Builder::new().name("kamera".into()).spawn(move || {
                if let Err(e) = unsafe { lesen(&stopp, &vorschau, &grau) } { *fehler.lock().unwrap() = Some(e); }
                stopp.store(true, Ordering::SeqCst);
            }).ok();
        }
        {
            let stopp = stopp.clone();
            std::thread::Builder::new().name("kamera-qr".into()).spawn(move || {
                let mut zuletzt = 0;
                while !stopp.load(Ordering::SeqCst) {
                    let bild = {
                        let g = grau.lock().unwrap();
                        (g.nr != zuletzt && g.breite > 0).then(|| { zuletzt = g.nr; (g.px.clone(), g.breite, g.hoehe) })
                    };
                    let Some((px, w, h)) = bild else { std::thread::sleep(Duration::from_millis(30)); continue };
                    let codes = crate::wlan::decode_qr_gray(&px, w, h);
                    if !codes.is_empty() && tx.send(codes).is_err() { break; }
                }
                *grau.lock().unwrap() = Grau::default();
            }).ok();
        }
        Kamera { stopp, vorschau, codes: rx, fehler }
    }

    /// Neueste Vorschau (einmal abholen).
    pub fn vorschau(&self) -> Option<Vorschau> { self.vorschau.lock().unwrap().take() }
    /// Seit dem letzten Aufruf gelesene QR-Texte.
    pub fn codes(&self) -> Vec<String> { self.codes.try_iter().flatten().collect() }
    /// Fehler des Lesefadens (Kamera fehlt, gesperrt, abgezogen).
    pub fn fehler(&self) -> Option<String> { self.fehler.lock().unwrap().take() }
    pub fn laeuft(&self) -> bool { !self.stopp.load(Ordering::SeqCst) }
}

impl Drop for Kamera {
    fn drop(&mut self) { self.stopp.store(true, Ordering::SeqCst); }
}

fn t(k: &str) -> String { crate::i18n::t(k) }

/// Kameraname aus den Geräteattributen.
unsafe fn name(a: &IMFActivate) -> String {
    let mut p = PWSTR::null();
    let mut n = 0u32;
    if a.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut p, &mut n).is_err() || p.is_null() { return String::new(); }
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

unsafe fn lesen(stopp: &AtomicBool, vorschau: &Mutex<Option<Vorschau>>, grau: &Mutex<Grau>) -> Result<(), String> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| e.message())?;
    let r = (|| -> Result<(), String> {
        let mut attr: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attr, 1).map_err(|e| e.message())?;
        let attr = attr.ok_or_else(|| t("camNone"))?;
        attr.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(|e| e.message())?;
        let mut liste: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut anzahl = 0u32;
        MFEnumDeviceSources(&attr, &mut liste, &mut anzahl).map_err(|e| e.message())?;
        let geraete: Vec<IMFActivate> = if liste.is_null() { vec![] } else {
            let v = std::slice::from_raw_parts_mut(liste, anzahl as usize).iter_mut().filter_map(Option::take).collect();
            CoTaskMemFree(Some(liste as *const _));
            v
        };
        // Infrarotkameras (Windows Hello) liefern kein brauchbares Bild.
        let ist_ir = |n: &str| { let n = n.to_lowercase(); n.contains(" ir ") || n.starts_with("ir ") || n.ends_with(" ir") || n.contains("infrared") || n.contains("infrarot") };
        let geraet = geraete.iter().find(|g| !ist_ir(&name(g))).or(geraete.first()).ok_or_else(|| t("camNone"))?;
        let quelle: IMFMediaSource = geraet.ActivateObject().map_err(|_| t("camBlocked"))?;
        let r = leser_lauf(&quelle, stopp, vorschau, grau);
        let _ = quelle.Shutdown();
        r
    })();
    let _ = MFShutdown();
    CoUninitialize();
    r
}

const STROM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

unsafe fn leser_lauf(quelle: &IMFMediaSource, stopp: &AtomicBool, vorschau: &Mutex<Option<Vorschau>>, grau: &Mutex<Grau>) -> Result<(), String> {
    let mut ra: Option<IMFAttributes> = None;
    MFCreateAttributes(&mut ra, 1).map_err(|e| e.message())?;
    let ra = ra.ok_or_else(|| t("camNone"))?;
    ra.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(|e| e.message())?;
    let leser = MFCreateSourceReaderFromMediaSource(quelle, &ra).map_err(|e| e.message())?;
    // Größtes Bildformat bis Full HD: Der Export-QR-Code ist dicht, 640 × 480 reicht dafür oft nicht.
    let mut beste: Option<(IMFMediaType, u64)> = None;
    for i in 0.. {
        let Ok(mt) = leser.GetNativeMediaType(STROM, i) else { break };
        let Ok(gr) = mt.GetUINT64(&MF_MT_FRAME_SIZE) else { continue };
        let (w, h) = ((gr >> 32) as u32, gr as u32);
        if w > 1920 || h > 1080 { continue; }
        if beste.as_ref().is_none_or(|(_, b)| ((b >> 32) * (b & 0xffff_ffff)) < (w as u64 * h as u64)) { beste = Some((mt, gr)); }
    }
    if let Some((mt, _)) = &beste { let _ = leser.SetCurrentMediaType(STROM, None, mt); }
    let rgb = MFCreateMediaType().map_err(|e| e.message())?;
    rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| e.message())?;
    rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| e.message())?;
    if let Some((_, gr)) = &beste { let _ = rgb.SetUINT64(&MF_MT_FRAME_SIZE, *gr); }
    leser.SetCurrentMediaType(STROM, None, &rgb).map_err(|e| e.message())?;
    let akt = leser.GetCurrentMediaType(STROM).map_err(|e| e.message())?;
    let gr = akt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| e.message())?;
    let (w, h) = ((gr >> 32) as usize, (gr & 0xffff_ffff) as usize);
    if w == 0 || h == 0 { return Err(t("camNone")); }
    // RGB32 ist ohne Angabe von unten nach oben gespeichert (negativer Zeilenabstand).
    let schritt = akt.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(-((w * 4) as i32));
    let mut nr = 0u64;
    let mut leer = 0;
    while !stopp.load(Ordering::SeqCst) {
        let mut flags = 0u32;
        let mut probe: Option<IMFSample> = None;
        leser.ReadSample(STROM, 0, None, Some(&mut flags), None, Some(&mut probe)).map_err(|_| t("camLost"))?;
        if flags & (MF_SOURCE_READERF_ERROR.0 as u32 | MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 { return Err(t("camLost")); }
        let Some(probe) = probe else {
            leer += 1;
            if leer > 300 { return Err(t("camLost")); }
            continue;
        };
        leer = 0;
        let puffer = probe.ConvertToContiguousBuffer().map_err(|e| e.message())?;
        let mut p: *mut u8 = std::ptr::null_mut();
        let mut laenge = 0u32;
        puffer.Lock(&mut p, None, Some(&mut laenge)).map_err(|e| e.message())?;
        let daten = std::slice::from_raw_parts(p, laenge as usize);
        let zeile = |y: usize| -> &[u8] {
            let z = if schritt < 0 { h - 1 - y } else { y };
            let s = schritt.unsigned_abs() as usize;
            &daten[(z * s).min(daten.len())..(z * s + w * 4).min(daten.len())]
        };
        let ok = daten.len() >= schritt.unsigned_abs() as usize * (h - 1) + w * 4;
        if ok {
            let mut g = Vec::with_capacity(w * h);
            for y in 0..h {
                for px in zeile(y).chunks_exact(4) { g.push(((px[2] as u32 * 77 + px[1] as u32 * 150 + px[0] as u32 * 29) >> 8) as u8); }
            }
            // Vorschau: verkleinert und gespiegelt
            let f = (w.max(h) as f32 / VORSCHAU as f32).max(1.0);
            let (vw, vh) = ((w as f32 / f) as usize, (h as f32 / f) as usize);
            let mut rgba = Vec::with_capacity(vw * vh * 4);
            for vy in 0..vh {
                let z = zeile(((vy as f32 * f) as usize).min(h - 1));
                for vx in 0..vw {
                    let x = (w - 1).saturating_sub((vx as f32 * f) as usize);
                    let px = &z[x * 4..x * 4 + 4];
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
            nr += 1;
            *grau.lock().unwrap() = Grau { px: g, breite: w, hoehe: h, nr };
            *vorschau.lock().unwrap() = Some(Vorschau { rgba, breite: vw as u32, hoehe: vh as u32 });
        }
        let _ = puffer.Unlock();
    }
    Ok(())
}

/// Testhilfe: Kamera öffnen, bis zu `sekunden` lesen; Bildgröße der Vorschau und gelesene Codes.
#[cfg(test)]
pub fn probelauf(sekunden: u64) -> Result<(u32, u32, Vec<String>), String> {
    let k = Kamera::start();
    let ende = std::time::Instant::now() + Duration::from_secs(sekunden);
    let (mut gr, mut codes) = ((0, 0), vec![]);
    while std::time::Instant::now() < ende {
        if let Some(e) = k.fehler() { return Err(e); }
        if let Some(v) = k.vorschau() { gr = (v.breite, v.hoehe); }
        codes.extend(k.codes());
        if !codes.is_empty() { break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((gr.0, gr.1, codes))
}


#[cfg(test)]
mod tests {
    /// Echte Kamera: liefert sie Bilder? (`--ignored`, schaltet die Kamera ein paar Sekunden ein)
    #[test]
    #[ignore]
    fn kamera_liefert_bilder() {
        let (w, h, codes) = super::probelauf(6).expect("Kamera");
        println!("Vorschau {w} × {h}, Codes: {}", codes.len());
        assert!(w > 0 && h > 0, "keine Bilder");
    }
}
