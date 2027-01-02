//! Eigenes WLAN des PCs (Windows „Mobiler Hotspot“) für den Abgleich, wenn das vorhandene Netz die Geräte trennt.
//! Der PC bleibt dabei im bisherigen WLAN. WPA2-verschlüsselt, Name und Passwort werden jedes Mal neu gewürfelt;
//! beim Schließen stellt Cardfold die vorherigen Hotspot-Einstellungen von Windows wieder her.

use std::net::IpAddr;

pub struct Netz { pub name: String, pub passwort: String }

/// Inhalt des QR-Codes, mit dem die Kamera-App dem WLAN beitritt.
pub fn qr_text(n: &Netz) -> String {
    let m = |s: &str| s.chars().flat_map(|c| if "\\;,:\"".contains(c) { vec!['\\', c] } else { vec![c] }).collect::<String>();
    format!("WIFI:T:WPA;S:{};P:{};;", m(&n.name), m(&n.passwort))
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::i18n;
    use std::sync::Mutex;
    use windows::core::{AgileReference, Result, HSTRING};
    use windows::Networking::Connectivity::{ConnectionProfile, NetworkInformation};
    use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager as Manager, TetheringCapability, TetheringOperationStatus, TetheringOperationalState};
    use windows::Security::Credentials::{PasswordCredential, PasswordVault};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};

    /// Unser offenes Netz mit den Hotspot-Einstellungen von vorher (Name, Passwort).
    struct Offen { m: AgileReference<Manager>, alt: (HSTRING, HSTRING), marke: isize }
    static OFFEN: Mutex<Option<Offen>> = Mutex::new(None);

    /// Kennung in der Windows-Anmeldeinformationsverwaltung: bisherige Einstellungen, falls Cardfold vor dem Schließen abbricht.
    const MERKER: &str = "Cardfold WLAN vorher";

    /// Hält fest, dass gerade ein Cardfold sein Netz offen hat. `None`, wenn es ein anderes ist.
    fn marke() -> Option<isize> {
        let name: Vec<u16> = "Local\\Cardfold-WLAN\0".encode_utf16().collect();
        let h: HANDLE = unsafe { windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if h.is_null() { return None; }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { unsafe { CloseHandle(h) }; return None; }
        Some(h as isize)
    }

    /// Windows öffnet den Hotspot nur zu einer bestehenden Verbindung; ohne Internet geht jede andere, die es erlaubt.
    fn manager() -> std::result::Result<Manager, String> {
        let geht = |p: &ConnectionProfile| Manager::GetTetheringCapabilityFromConnectionProfile(p).is_ok_and(|c| c == TetheringCapability::Enabled);
        if let Ok(m) = NetworkInformation::GetInternetConnectionProfile().and_then(|p| Manager::CreateFromConnectionProfile(&p)) { return Ok(m); }
        let p = NetworkInformation::GetConnectionProfiles().ok().and_then(|l| l.into_iter().find(geht));
        p.and_then(|p| Manager::CreateFromConnectionProfile(&p).ok()).ok_or_else(|| i18n::t("netNoConnection"))
    }

    pub fn offen() -> bool { OFFEN.lock().unwrap().is_some() }

    fn setzen(m: &Manager, name: &HSTRING, pw: &HSTRING) -> Result<()> {
        let c = m.GetCurrentAccessPointConfiguration()?;
        c.SetSsid(name)?;
        c.SetPassphrase(pw)?;
        m.ConfigureAccessPointAsync(&c)?.join()
    }

    fn zuruecksetzen(m: &Manager, alt: &(HSTRING, HSTRING)) {
        let _ = m.StopTetheringAsync().and_then(|o| o.join());
        if setzen(m, &alt.0, &alt.1).is_ok() { merker_loeschen(); }
    }

    fn merker() -> Option<PasswordCredential> { PasswordVault::new().ok()?.FindAllByResource(&HSTRING::from(MERKER)).ok()?.into_iter().next() }
    fn merker_loeschen() { if let (Ok(v), Some(c)) = (PasswordVault::new(), merker()) { let _ = v.Remove(&c); } }

    /// Nach einem Absturz mit offenem Netz: schließen und die früheren Hotspot-Einstellungen zurückgeben.
    pub fn nach_absturz() {
        let Some(c) = merker() else { return };
        let Some(h) = marke() else { return };
        if let (Ok(m), Ok(name), Ok(())) = (manager(), c.UserName(), c.RetrievePassword()) {
            if let Ok(pw) = c.Password() { zuruecksetzen(&m, &(name, pw)); }
        }
        unsafe { CloseHandle(h as HANDLE) };
    }

    pub fn oeffnen() -> std::result::Result<Netz, String> {
        let f = |e: windows::core::Error| e.message().to_string();
        let m = manager()?;
        let c = m.GetCurrentAccessPointConfiguration().map_err(f)?;
        let alt = (c.Ssid().map_err(f)?, c.Passphrase().map_err(f)?);
        // Läuft schon ein Hotspot (vom Benutzer oder von uns), wird er benutzt und nicht verändert.
        if m.TetheringOperationalState().map_err(f)? == TetheringOperationalState::On { return Ok(Netz { name: alt.0.to_string(), passwort: alt.1.to_string() }); }
        let mut z = [0u8; 20];
        getrandom::fill(&mut z).map_err(|e| e.to_string())?;
        // Ohne verwechselbare Zeichen, falls das Passwort getippt werden muss (16 aus 32 Zeichen = 80 Bit)
        let pw: String = z[..16].iter().map(|b| b"abcdefghjkmnpqrstuvwxyz234567892"[(b & 31) as usize] as char).collect();
        let name = format!("Cardfold {:04}", u32::from_le_bytes([z[16], z[17], z[18], z[19]]) % 10_000);
        let marke = marke().ok_or_else(|| i18n::t("netOpenElsewhere"))?;
        // Erst merken, dann ändern: So gehen die Einstellungen auch bei einem Absturz nicht verloren.
        if merker().is_none() { let _ = PasswordCredential::CreatePasswordCredential(&HSTRING::from(MERKER), &alt.0, &alt.1).and_then(|c| PasswordVault::new()?.Add(&c)); }
        *OFFEN.lock().unwrap() = Some(Offen { m: AgileReference::new(&m).map_err(f)?, alt, marke });
        let r = setzen(&m, &HSTRING::from(&name), &HSTRING::from(&pw)).and_then(|_| m.StartTetheringAsync()?.join()).and_then(|r| Ok((r.Status()?, r.AdditionalErrorMessage()?)));
        match r {
            Ok((TetheringOperationStatus::Success, _)) => {
                // Die Adresse des neuen Netzes (192.168.137.1) kommt einen Augenblick später; sie gehört in den Kopplungscode.
                for _ in 0..24 {
                    if crate::sync::local_addrs().iter().any(|(ip, _)| ip.octets()[..3] == [192, 168, 137]) { break; }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                Ok(Netz { name, passwort: pw })
            }
            r => {
                schliessen();
                Err(match r {
                    Ok((TetheringOperationStatus::WiFiDeviceOff, _)) => i18n::t("netWifiOff"),
                    Ok((s, t)) => if t.is_empty() { format!("Windows {}", s.0) } else { t.to_string() },
                    Err(e) => f(e),
                })
            }
        }
    }

    /// Nur ein selbst geöffnetes Netz schließen.
    pub fn schliessen() {
        let Some(o) = OFFEN.lock().unwrap().take() else { return };
        if let Ok(m) = o.m.resolve() { zuruecksetzen(&m, &o.alt); }
        unsafe { CloseHandle(o.marke as HANDLE) };
    }

    pub fn geraete() -> Vec<IpAddr> {
        let Some(m) = OFFEN.lock().unwrap().as_ref().and_then(|o| o.m.resolve().ok()) else { return vec![] };
        let l = || -> Result<Vec<IpAddr>> {
            let mut v = vec![];
            for c in m.GetTetheringClients()? { for h in c.HostNames()? { if let Ok(ip) = h.ToString()?.to_string().parse::<IpAddr>() { if ip.is_ipv4() { v.push(ip); } } } }
            Ok(v)
        };
        l().unwrap_or_default()
    }
}
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod sonst {
    use super::*;
    pub fn offen() -> bool { false }
    pub fn oeffnen() -> Result<Netz, String> { Err(crate::i18n::t("netWindowsOnly")) }
    pub fn schliessen() {}
    pub fn nach_absturz() {}
    pub fn geraete() -> Vec<IpAddr> { vec![] }
}
#[cfg(not(windows))]
pub use sonst::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr() { assert_eq!(qr_text(&Netz { name: "Cardfold 12;3".into(), passwort: "ab:c".into() }), "WIFI:T:WPA;S:Cardfold 12\\;3;P:ab\\:c;;"); }

    /// Öffnet das Netz wirklich und schließt es wieder (von Hand; zeigt kein Passwort).
    #[test]
    #[ignore]
    fn auf_und_zu() {
        let n = oeffnen().expect("öffnen");
        println!("offen: {} ({} Zeichen Passwort), Geräte {:?}", n.name, n.passwort.len(), geraete());
        println!("Adressen: {:?}", crate::sync::local_addrs());
        std::thread::sleep(std::time::Duration::from_secs(4));
        schliessen();
        assert!(!offen());
    }
}
