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
    use std::sync::Mutex;
    use windows::core::{Result, HSTRING};
    use windows::Networking::Connectivity::NetworkInformation;
    use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager as Manager, TetheringOperationStatus, TetheringOperationalState};

    /// Hotspot-Einstellungen von vorher (Name, Passwort), solange unser Netz offen ist.
    static VORHER: Mutex<Option<(HSTRING, HSTRING)>> = Mutex::new(None);

    fn manager() -> Result<Manager> { Manager::CreateFromConnectionProfile(&NetworkInformation::GetInternetConnectionProfile()?) }

    pub fn offen() -> bool { VORHER.lock().unwrap().is_some() }

    fn setzen(m: &Manager, name: &HSTRING, pw: &HSTRING) -> Result<()> {
        let c = m.GetCurrentAccessPointConfiguration()?;
        c.SetSsid(name)?;
        c.SetPassphrase(pw)?;
        m.ConfigureAccessPointAsync(&c)?.join()
    }

    pub fn oeffnen() -> std::result::Result<Netz, String> {
        let f = |e: windows::core::Error| e.message().to_string();
        let m = manager().map_err(f)?;
        let c = m.GetCurrentAccessPointConfiguration().map_err(f)?;
        let alt = (c.Ssid().map_err(f)?, c.Passphrase().map_err(f)?);
        // Läuft schon ein Hotspot (vom Benutzer oder von uns), wird er benutzt und nicht verändert.
        if m.TetheringOperationalState().map_err(f)? == TetheringOperationalState::On { return Ok(Netz { name: alt.0.to_string(), passwort: alt.1.to_string() }); }
        let mut z = [0u8; 20];
        getrandom::fill(&mut z).map_err(|e| e.to_string())?;
        // Ohne verwechselbare Zeichen, falls das Passwort getippt werden muss (16 aus 32 Zeichen = 80 Bit)
        let pw: String = z[..16].iter().map(|b| b"abcdefghjkmnpqrstuvwxyz234567892"[(b & 31) as usize] as char).collect();
        let name = format!("Cardfold {:04}", u32::from_le_bytes([z[16], z[17], z[18], z[19]]) % 10_000);
        *VORHER.lock().unwrap() = Some(alt);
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
            r => { schliessen(); Err(match r { Ok((s, t)) => if t.is_empty() { format!("Windows {}", s.0) } else { t.to_string() }, Err(e) => f(e) }) }
        }
    }

    /// Nur ein selbst geöffnetes Netz schließen.
    pub fn schliessen() {
        let Some((name, pw)) = VORHER.lock().unwrap().take() else { return };
        if let Ok(m) = manager() {
            let _ = m.StopTetheringAsync().and_then(|o| o.join());
            let _ = setzen(&m, &name, &pw);
        }
    }

    pub fn geraete() -> Vec<IpAddr> {
        if !offen() { return vec![]; }
        let l = || -> Result<Vec<IpAddr>> {
            let mut v = vec![];
            for c in manager()?.GetTetheringClients()? { for h in c.HostNames()? { if let Ok(ip) = h.ToString()?.to_string().parse::<IpAddr>() { if ip.is_ipv4() { v.push(ip); } } } }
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
    pub fn oeffnen() -> Result<Netz, String> { Err("nur unter Windows".into()) }
    pub fn schliessen() {}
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
