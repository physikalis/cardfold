//! Linux: Kamera über die Kernelschnittstelle Video4Linux2 (keine weitere Bibliothek). Gelesen wird MJPEG oder YUYV.

use super::{Ablage, Bild};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};

fn t(k: &str) -> String { crate::i18n::t(k) }

const AUFNAHME: u32 = 1; // V4L2_BUF_TYPE_VIDEO_CAPTURE
const MMAP: u32 = 1;
const MJPG: u32 = u32::from_le_bytes(*b"MJPG");
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const PUFFER: u32 = 4;

/// Feste Größen der Kernelstrukturen auf 64-Bit-Systemen (linux/videodev2.h).
const CAPABILITY: usize = 104;
const FORMAT: usize = 208;
const REQBUFS: usize = 20;
const BUFFER: usize = 88;

const fn nummer(richtung: u32, nr: u32, groesse: usize) -> u32 { richtung << 30 | (groesse as u32) << 16 | 0x56 << 8 | nr }
const LESEN: u32 = 2;
const BEIDE: u32 = 3;

fn ruf<const N: usize>(f: &File, nr: u32, b: &mut [u8; N]) -> std::io::Result<()> {
    loop {
        // SAFETY: `nr` enthält die Größe N, der Puffer ist genau so groß.
        if unsafe { libc::ioctl(f.as_raw_fd(), nr as _, b.as_mut_ptr()) } == 0 { return Ok(()); }
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EINTR) { return Err(e); }
    }
}
fn u(b: &[u8], o: usize) -> u32 { u32::from_ne_bytes(b[o..o + 4].try_into().unwrap()) }
fn setze(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_ne_bytes()); }

/// Eingeblendeter Bildpuffer
struct Karte { p: *mut libc::c_void, n: usize }
impl Drop for Karte { fn drop(&mut self) { unsafe { libc::munmap(self.p, self.n); } } }

struct Format { breite: usize, hoehe: usize, art: u32, schritt: usize }

/// Gerät öffnen und einstellen. `Ok(None)` = keine brauchbare Kamera (Infrarot, Ausgabe, Metadaten).
fn oeffnen(pfad: &str) -> std::io::Result<Option<(File, Format)>> {
    let f = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(pfad)?;
    let mut c = [0u8; CAPABILITY];
    if ruf(&f, nummer(LESEN, 0, CAPABILITY), &mut c).is_err() { return Ok(None); }
    let kann = if u(&c, 84) & 0x8000_0000 != 0 { u(&c, 88) } else { u(&c, 84) };
    if kann & 1 == 0 || kann & 0x0400_0000 == 0 { return Ok(None); }
    // Full HD als MJPEG: Der Export-QR-Code ist dicht, 640 × 480 reicht dafür oft nicht. Sonst unkomprimiert.
    for (art, b, h) in [(MJPG, 1920, 1080), (YUYV, 1280, 720)] {
        let mut m = [0u8; FORMAT];
        for (o, v) in [(0, AUFNAHME), (8, b), (12, h), (16, art), (20, 0)] { setze(&mut m, o, v); }
        match ruf(&f, nummer(BEIDE, 5, FORMAT), &mut m) {
            Ok(()) => {
                let r = Format { breite: u(&m, 8) as usize, hoehe: u(&m, 12) as usize, art: u(&m, 16), schritt: u(&m, 24) as usize };
                if r.art == art && r.breite > 0 && r.hoehe > 0 { return Ok(Some((f, r))); }
            }
            Err(e) if e.raw_os_error() == Some(libc::EBUSY) => return Err(e),
            Err(_) => {}
        }
    }
    Ok(None)
}

pub fn lesen(stopp: &AtomicBool, ablage: &Ablage) -> Result<(), String> {
    let mut gesperrt = false;
    let mut gefunden = None;
    for i in 0..64 {
        let p = format!("/dev/video{i}");
        if !std::path::Path::new(&p).exists() { continue; }
        match oeffnen(&p) { Ok(Some(k)) => { gefunden = Some(k); break; } Ok(None) => {} Err(_) => gesperrt = true }
    }
    let Some((f, form)) = gefunden else { return Err(t(if gesperrt { "camBlockedLinux" } else { "camNone" })) };
    let fehler = |_| t("camBlockedLinux");
    let mut r = [0u8; REQBUFS];
    for (o, v) in [(0, PUFFER), (4, AUFNAHME), (8, MMAP)] { setze(&mut r, o, v); }
    ruf(&f, nummer(BEIDE, 8, REQBUFS), &mut r).map_err(fehler)?;
    let kopf = |i: u32| { let mut b = [0u8; BUFFER]; for (o, v) in [(0, i), (4, AUFNAHME), (60, MMAP)] { setze(&mut b, o, v); } b };
    let mut karten = vec![];
    for i in 0..u(&r, 0) {
        let mut b = kopf(i);
        ruf(&f, nummer(BEIDE, 9, BUFFER), &mut b).map_err(fehler)?;
        let n = u(&b, 72) as usize;
        // SAFETY: Versatz und Länge stammen vom Treiber; die Karte lebt bis zum Ende der Aufnahme.
        let p = unsafe { libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, f.as_raw_fd(), u(&b, 64) as libc::off_t) };
        if p == libc::MAP_FAILED { return Err(t("camBlockedLinux")); }
        karten.push(Karte { p, n });
        ruf(&f, nummer(BEIDE, 15, BUFFER), &mut b).map_err(fehler)?;
    }
    let mut an = AUFNAHME.to_ne_bytes();
    ruf(&f, nummer(1, 18, 4), &mut an).map_err(fehler)?;
    let r = (|| {
        let mut leer = 0;
        while !stopp.load(Ordering::SeqCst) {
            let mut w = libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: ein gültiger Eintrag
            let n = unsafe { libc::poll(&mut w, 1, 200) };
            if n <= 0 || w.revents & libc::POLLIN == 0 {
                if w.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 { return Err(t("camLost")); }
                leer += 1;
                if leer > 50 { return Err(t("camLost")); }
                continue;
            }
            let mut b = kopf(0);
            match ruf(&f, nummer(BEIDE, 17, BUFFER), &mut b) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => return Err(t("camLost")),
            }
            let k = &karten[u(&b, 0) as usize];
            // SAFETY: Zwischen DQBUF und QBUF gehört der Puffer uns.
            let daten = unsafe { std::slice::from_raw_parts(k.p as *const u8, (u(&b, 8) as usize).min(k.n)) };
            if let Some(bild) = wandeln(daten, &form) { leer = 0; ablage.neu(&bild); } else { leer += 1; if leer > 50 { return Err(t("camLost")); } }
            ruf(&f, nummer(BEIDE, 15, BUFFER), &mut b).map_err(|_| t("camLost"))?;
        }
        Ok(())
    })();
    let _ = ruf(&f, nummer(1, 19, 4), &mut an);
    r
}

fn wandeln(d: &[u8], f: &Format) -> Option<Bild> {
    if f.art == MJPG {
        let b = image::load_from_memory_with_format(d, image::ImageFormat::Jpeg).ok()?.into_rgb8();
        return Some(Bild { breite: b.width() as usize, hoehe: b.height() as usize, rgb: b.into_raw() });
    }
    let schritt = f.schritt.max(f.breite * 2);
    if d.len() < schritt * f.hoehe { return None; }
    let mut rgb = Vec::with_capacity(f.breite * f.hoehe * 3);
    for z in d.chunks(schritt).take(f.hoehe) {
        for p in z[..f.breite / 2 * 4].chunks_exact(4) {
            let (cb, cr) = (p[1] as i32 - 128, p[3] as i32 - 128);
            for y in [p[0], p[2]] {
                let y = (y as i32 - 16) * 298;
                for v in [y + 409 * cr, y - 100 * cb - 208 * cr, y + 516 * cb] { rgb.push(((v + 128) >> 8).clamp(0, 255) as u8); }
            }
        }
    }
    Some(Bild { breite: f.breite / 2 * 2, hoehe: f.hoehe, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farben_und_rufnummern() {
        let f = Format { breite: 2, hoehe: 1, art: YUYV, schritt: 4 };
        assert_eq!(wandeln(&[235, 128, 16, 128], &f).unwrap().rgb, [255, 255, 255, 0, 0, 0]);
        assert!(wandeln(&[235, 128], &f).is_none());
        // Werte aus linux/videodev2.h
        assert_eq!((nummer(LESEN, 0, CAPABILITY), nummer(BEIDE, 5, FORMAT), nummer(BEIDE, 17, BUFFER)), (0x8068_5600, 0xc0d0_5605, 0xc058_5611));
    }
}
