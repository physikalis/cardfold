//! Kamera am PC zum Lesen von QR-Codes (Google-Authenticator-Export vom Handybildschirm).
//!
//! Ein Faden liest Bilder (`kamera_win.rs`, `kamera_linux.rs`) und legt das jeweils neueste als Graustufenbild und als
//! kleine, gespiegelte Vorschau ab; ein zweiter Faden sucht im neuesten Graustufenbild nach QR-Codes. Bilder bleiben
//! nur im Arbeitsspeicher und werden beim Beenden verworfen.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

#[cfg_attr(windows, path = "kamera_win.rs")]
#[cfg_attr(not(windows), path = "kamera_linux.rs")]
mod system;

/// Größte Seitenlänge der Vorschau (Pixel).
const VORSCHAU: usize = 480;

/// Kleine Vorschau (RGBA, gespiegelt wie ein Spiegel, damit das Ausrichten leichtfällt).
pub struct Vorschau { pub rgba: Vec<u8>, pub breite: u32, pub hoehe: u32 }

#[derive(Default)]
struct Grau { px: Vec<u8>, breite: usize, hoehe: usize, nr: u64 }

/// Ein Kamerabild (RGB, oben links beginnend)
pub struct Bild { pub rgb: Vec<u8>, pub breite: usize, pub hoehe: usize }

/// Hierhin legt der Lesefaden jeweils das neueste Bild: Graustufen für die Codesuche und die Vorschau.
pub struct Ablage { vorschau: Arc<Mutex<Option<Vorschau>>>, grau: Arc<Mutex<Grau>> }

impl Ablage {
    pub fn neu(&self, b: &Bild) {
        let (w, h) = (b.breite, b.hoehe);
        let px = b.rgb.chunks_exact(3).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
        // Vorschau: verkleinert und gespiegelt
        let f = (w.max(h) as f32 / VORSCHAU as f32).max(1.0);
        let (vw, vh) = ((w as f32 / f) as usize, (h as f32 / f) as usize);
        let mut rgba = Vec::with_capacity(vw * vh * 4);
        for vy in 0..vh {
            let z = &b.rgb[((vy as f32 * f) as usize).min(h - 1) * w * 3..];
            for vx in 0..vw {
                let x = (w - 1).saturating_sub((vx as f32 * f) as usize) * 3;
                rgba.extend_from_slice(&[z[x], z[x + 1], z[x + 2], 255]);
            }
        }
        let mut g = self.grau.lock().unwrap();
        *g = Grau { px, breite: w, hoehe: h, nr: g.nr + 1 };
        *self.vorschau.lock().unwrap() = Some(Vorschau { rgba, breite: vw as u32, hoehe: vh as u32 });
    }
}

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
                if let Err(e) = system::lesen(&stopp, &Ablage { vorschau, grau }) { *fehler.lock().unwrap() = Some(e); }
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
