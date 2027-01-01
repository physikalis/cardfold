//! Weitere Wege zu den eigenen Geräten, wenn das WLAN sie voneinander trennt (Hotel, Schule) – nur am PC.
//!
//! - iPhone/iPad am USB-Kabel: über den Apple-Gerätedienst (usbmuxd, unter Windows 127.0.0.1:27015), den iTunes
//!   bzw. „Apple-Geräte“ mitbringt. Das Gerät muss dem PC vertrauen und Cardfold dort offen sein.
//! - Android am USB-Kabel: über den laufenden adb-Dienst (127.0.0.1:5037), falls USB-Debugging an ist. Ohne
//!   Debugging geht USB-Tethering: das ist ein gewöhnliches Netz und braucht hier nichts.
//! - Geräte im eigenen WLAN des PCs (`eigenes_netz`).
//!
//! Alle Wege führen in denselben Dienst wie im WLAN (Port 47821): gleiche Verschlüsselung, gleiche Geräteprüfung.

use crate::sync::{TCP_PORT, USB_IP};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, PartialEq, Debug)]
enum Kabel { Apple(String), Android(String) }

/// Bekannte Kabelgeräte; die Stelle in der Liste ist der Port der Platzhalteradresse.
static GERAETE: Mutex<Vec<Kabel>> = Mutex::new(Vec::new());

pub fn einrichten() {
    let _ = crate::sync::ZUSATZWEGE.set(liste);
    let _ = crate::sync::WAEHLER.set(waehlen);
}

fn adresse(k: Kabel) -> SocketAddr {
    let mut g = GERAETE.lock().unwrap();
    let i = g.iter().position(|x| *x == k).unwrap_or_else(|| { g.push(k); g.len() - 1 });
    SocketAddr::from((USB_IP, i as u16 + 1))
}

fn liste() -> Vec<(String, SocketAddr)> {
    let mut v: Vec<(String, SocketAddr)> = apple_liste().unwrap_or_default().into_iter().map(|(_, s)| ("iPhone/iPad · USB".to_string(), adresse(Kabel::Apple(s)))).collect();
    v.extend(adb_liste().unwrap_or_default().into_iter().map(|s| ("Android · USB".to_string(), adresse(Kabel::Android(s)))));
    v.extend(crate::eigenes_netz::geraete().into_iter().map(|ip| ("WLAN".to_string(), SocketAddr::new(ip, TCP_PORT))));
    v
}

fn waehlen(a: SocketAddr) -> Option<Result<TcpStream>> {
    if a.ip() != std::net::IpAddr::V4(USB_IP) { return None; }
    let k = GERAETE.lock().unwrap().get((a.port() as usize).wrapping_sub(1)).cloned();
    Some(match k {
        Some(Kabel::Apple(s)) => apple_verbinden(&s),
        Some(Kabel::Android(s)) => adb_verbinden(&s),
        None => Err(ErrorKind::NotFound.into()),
    })
}

fn dienst(port: u16) -> Result<TcpStream> {
    let s = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(400))?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    Ok(s)
}

// ---- Apple: usbmuxd ----

fn apple_frage(s: &mut TcpStream, inhalt: &str) -> Result<String> {
    let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>ClientVersionString</key><string>cardfold</string><key>ProgName</key><string>cardfold</string>{inhalt}</dict></plist>");
    let mut b = Vec::with_capacity(16 + x.len());
    for n in [16 + x.len() as u32, 1, 8, 1] { b.extend_from_slice(&n.to_le_bytes()); }
    b.extend_from_slice(x.as_bytes());
    s.write_all(&b)?;
    let mut k = [0u8; 16];
    s.read_exact(&mut k)?;
    let n = u32::from_le_bytes([k[0], k[1], k[2], k[3]]) as usize;
    if !(16..=1 << 20).contains(&n) { return Err(ErrorKind::InvalidData.into()); }
    let mut a = vec![0u8; n - 16];
    s.read_exact(&mut a)?;
    Ok(String::from_utf8_lossy(&a).into())
}

/// Wert hinter `<key>name</key>` in einem flachen Stück Plist.
fn wert<'a>(t: &'a str, name: &str) -> Option<&'a str> {
    let r = &t[t.find(&format!("<key>{name}</key>"))? + name.len() + 11..];
    let r = &r[r.find('>')? + 1..];
    Some(r[..r.find('<')?].trim())
}

/// Nummer und Seriennummer der Geräte am Kabel (nicht die über WLAN gekoppelten).
fn geraete_lesen(antwort: &str) -> Vec<(u32, String)> {
    antwort.split("<key>Properties</key>").skip(1).filter(|t| wert(t, "ConnectionType") == Some("USB"))
        .filter_map(|t| Some((wert(t, "DeviceID")?.parse().ok()?, wert(t, "SerialNumber")?.to_string()))).collect()
}

fn apple_liste() -> Result<Vec<(u32, String)>> {
    if !cfg!(windows) { return Ok(vec![]); }
    Ok(geraete_lesen(&apple_frage(&mut dienst(27015)?, "<key>MessageType</key><string>ListDevices</string>")?))
}

fn apple_verbinden(seriennummer: &str) -> Result<TcpStream> {
    let id = apple_liste()?.into_iter().find(|(_, s)| s == seriennummer).ok_or(ErrorKind::NotConnected)?.0;
    let mut s = dienst(27015)?;
    let a = apple_frage(&mut s, &format!("<key>MessageType</key><string>Connect</string><key>DeviceID</key><integer>{id}</integer><key>PortNumber</key><integer>{}</integer>", TCP_PORT.swap_bytes()))?;
    if wert(&a, "Number") == Some("0") { Ok(s) } else { Err(Error::new(ErrorKind::ConnectionRefused, "USB")) }
}

// ---- Android: adb ----

fn adb_frage(s: &mut TcpStream, f: &str) -> Result<()> {
    s.write_all(format!("{:04x}{f}", f.len()).as_bytes())?;
    let mut b = [0u8; 4];
    s.read_exact(&mut b)?;
    if &b == b"OKAY" { Ok(()) } else { Err(Error::new(ErrorKind::ConnectionRefused, "USB")) }
}

fn adb_liste() -> Result<Vec<String>> {
    let mut s = dienst(5037)?;
    adb_frage(&mut s, "host:devices")?;
    let mut n = [0u8; 4];
    s.read_exact(&mut n)?;
    let n = std::str::from_utf8(&n).ok().and_then(|t| usize::from_str_radix(t, 16).ok()).ok_or(ErrorKind::InvalidData)?;
    let mut b = vec![0u8; n];
    s.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).lines().filter_map(|l| l.split_once('\t')).filter(|(s, z)| *z == "device" && !s.starts_with("emulator-")).map(|(s, _)| s.to_string()).collect())
}

fn adb_verbinden(seriennummer: &str) -> Result<TcpStream> {
    let mut s = dienst(5037)?;
    adb_frage(&mut s, &format!("host:transport:{seriennummer}"))?;
    adb_frage(&mut s, &format!("tcp:{TCP_PORT}"))?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_lesen() {
        let t = "<dict><key>DeviceList</key><array><dict><key>DeviceID</key><integer>4</integer><key>MessageType</key><string>Attached</string><key>Properties</key><dict><key>ConnectionType</key><string>USB</string><key>DeviceID</key><integer>4</integer><key>SerialNumber</key><string>00001-A</string></dict></dict>\
                 <dict><key>DeviceID</key><integer>5</integer><key>Properties</key><dict><key>ConnectionType</key><string>Network</string><key>DeviceID</key><integer>5</integer><key>SerialNumber</key><string>00001-B</string></dict></dict></array></dict>";
        assert_eq!(geraete_lesen(t), vec![(4, "00001-A".to_string())]);
        assert_eq!(wert("<key>Number</key>\n<integer>3</integer>", "Number"), Some("3"));
    }

    /// Mit echtem Gerät am Kabel (von Hand, zeigt nur die Zahl und ob Cardfold dort antwortet).
    #[test]
    #[ignore]
    fn am_kabel() {
        let l = liste();
        println!("Geräte am Kabel: {}", l.len());
        for (n, a) in l { println!("{n}: {:?}", waehlen(a).unwrap().map(|_| "verbunden")); }
    }
}
