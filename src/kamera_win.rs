//! Windows: Laptop- bzw. USB-Kamera zum Lesen von QR-Codes (Google-Authenticator-Export vom Handybildschirm).
//!
//! Media Foundation (Bestandteil von Windows, keine weitere Bibliothek): Quellleser im Synchronbetrieb, Ausgabe
//! RGB32. Infrarotkameras (Windows Hello) werden übergangen.

#![allow(unsafe_op_in_unsafe_fn)]

use super::{Ablage, Bild};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::PWSTR;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED};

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

pub fn lesen(stopp: &AtomicBool, ablage: &Ablage) -> Result<(), String> { unsafe { lesen_mf(stopp, ablage) } }

unsafe fn lesen_mf(stopp: &AtomicBool, ablage: &Ablage) -> Result<(), String> {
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
        let r = leser_lauf(&quelle, stopp, ablage);
        let _ = quelle.Shutdown();
        r
    })();
    let _ = MFShutdown();
    CoUninitialize();
    r
}

const STROM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

unsafe fn leser_lauf(quelle: &IMFMediaSource, stopp: &AtomicBool, ablage: &Ablage) -> Result<(), String> {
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
            let mut rgb = Vec::with_capacity(w * h * 3);
            for y in 0..h { for px in zeile(y).chunks_exact(4) { rgb.extend_from_slice(&[px[2], px[1], px[0]]); } }
            ablage.neu(&Bild { rgb, breite: w, hoehe: h });
        }
        let _ = puffer.Unlock();
    }
    Ok(())
}
