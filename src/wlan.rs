//! WLAN-Zugänge übernehmen: aus den WLAN-Profilen von Windows und aus WLAN-QR-Codes
//! (`WIFI:T:WPA;S:…;P:…;;`, so wie Android „Teilen“ sie zeigt).

use crate::vault::{Entry, ImportOp, Vault};

#[derive(Clone, Debug, PartialEq)]
pub struct Wlan {
    pub ssid: String,
    /// Kennwort im Klartext; `None`, wenn Windows es nur verschlüsselt herausgibt.
    pub password: Option<String>,
    /// wpa3, wpa2, wpa, wep oder none (Werte des Felds „WiFi Security“).
    pub security: String,
    pub hidden: bool,
}

// ---- QR-Code -------------------------------------------------------------------------------------

/// WLAN-QR-Inhalt zerlegen. Reihenfolge der Teile ist frei, `\` maskiert Sonderzeichen.
pub fn parse_qr(text: &str) -> Option<Wlan> {
    let rest = text.trim().strip_prefix("WIFI:").or_else(|| text.trim().strip_prefix("wifi:"))?;
    let mut parts: Vec<(String, String)> = vec![];
    let mut cur = String::new();
    let mut esc = false;
    for c in rest.chars() {
        if esc { cur.push(c); esc = false; continue; }
        match c {
            '\\' => esc = true,
            ';' => {
                if let Some((k, v)) = cur.split_once(':') { parts.push((k.trim().to_ascii_uppercase(), v.to_string())); }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if let Some((k, v)) = cur.split_once(':') { parts.push((k.trim().to_ascii_uppercase(), v.to_string())); }
    let get = |k: &str| parts.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
    let ssid = get("S")?;
    if ssid.is_empty() { return None; }
    let t = get("T").unwrap_or_default().to_ascii_uppercase();
    let security = match t.as_str() {
        "" | "NOPASS" => "none",
        "WEP" => "wep",
        "SAE" | "WPA3" => "wpa3",
        _ => "wpa2",
    }.to_string();
    let password = get("P").filter(|_| security != "none");
    let hidden = get("H").map(|h| h.eq_ignore_ascii_case("true")).unwrap_or(false);
    Some(Wlan { ssid, password, security, hidden })
}

/// QR-Code aus einem Bild lesen (Graustufen, eine Zeile = `width` Bytes).
pub fn decode_qr_gray(gray: &[u8], width: usize, height: usize) -> Vec<String> {
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| gray[y * width + x]);
    img.detect_grids().into_iter().filter_map(|g| g.decode().ok().map(|(_, s)| s)).collect()
}

/// QR-Codes aus einer Bilddatei (Bildschirmfoto, Foto) lesen. Große Bilder werden zusätzlich verkleinert versucht.
pub fn decode_qr_file(path: &std::path::Path) -> Result<Vec<String>, String> {
    let img = slint::Image::load_from_path(path).map_err(|_| "Bild nicht lesbar".to_string())?;
    let Some(buf) = img.to_rgba8() else { return Err("Bild nicht lesbar".into()) };
    let (w, h) = (buf.width() as usize, buf.height() as usize);
    let px = buf.as_slice();
    let gray: Vec<u8> = px.iter().map(|p| ((p.r as u32 * 77 + p.g as u32 * 150 + p.b as u32 * 29) >> 8) as u8).collect();
    let found = decode_qr_gray(&gray, w, h);
    if !found.is_empty() { return Ok(found); }
    // Sehr große Bildschirmfotos: halbe Größe probieren (rqrr findet kleine Module dann oft besser).
    if w > 1600 || h > 1600 {
        let (w2, h2) = (w / 2, h / 2);
        let small: Vec<u8> = (0..h2).flat_map(|y| { let g = &gray; (0..w2).map(move |x| {
            let s = g[2 * y * w + 2 * x] as u32 + g[2 * y * w + 2 * x + 1] as u32 + g[(2 * y + 1) * w + 2 * x] as u32 + g[(2 * y + 1) * w + 2 * x + 1] as u32;
            (s / 4) as u8 }) }).collect();
        return Ok(decode_qr_gray(&small, w2, h2));
    }
    Ok(vec![])
}

// ---- Profil-XML von Windows ------------------------------------------------------------------------

fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&close)? + a;
    Some(&xml[a..b])
}

fn unxml(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn hex_to_string(h: &str) -> Option<String> {
    let b: Option<Vec<u8>> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect();
    String::from_utf8(b?).ok()
}

/// Ein WLAN-Profil (XML wie `netsh wlan export profile`) lesen. Firmennetze (802.1X) liefern `None`.
pub fn parse_profile_xml(xml: &str) -> Option<Wlan> {
    let ssid_block = tag(xml, "SSID")?;
    let ssid = tag(ssid_block, "name").map(unxml).or_else(|| tag(ssid_block, "hex").and_then(hex_to_string))?;
    let auth = tag(xml, "authentication").unwrap_or("open").to_ascii_lowercase();
    if auth.ends_with("psk") || auth == "open" || auth == "shared" || auth.starts_with("wpa3sae") || auth == "owe" {} else { return None; }
    let enc = tag(xml, "encryption").unwrap_or("none").to_ascii_lowercase();
    let security = if auth.starts_with("wpa3") { "wpa3" } else if auth == "wpa2psk" { "wpa2" } else if auth == "wpapsk" { "wpa" }
        else if enc == "wep" { "wep" } else { "none" }.to_string();
    let protected = tag(xml, "protected").map(|p| p.trim() == "true").unwrap_or(false);
    let key = tag(xml, "keyMaterial").map(unxml);
    let password = if security == "none" { None } else if protected { None } else { key };
    let hidden = tag(xml, "nonBroadcast").map(|v| v.trim() == "true").unwrap_or(false);
    Some(Wlan { ssid, password, security, hidden })
}

/// Profile mit gleicher SSID (z. B. von zwei WLAN-Adaptern) zusammenfassen; mit Kennwort gewinnt.
pub fn dedupe(list: Vec<Wlan>) -> Vec<Wlan> {
    let mut out: Vec<Wlan> = vec![];
    for w in list {
        match out.iter_mut().find(|o| o.ssid == w.ssid) {
            Some(o) => if o.password.is_none() && w.password.is_some() { *o = w; },
            None => out.push(w),
        }
    }
    out.sort_by_key(|w| w.ssid.to_lowercase());
    out
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::NetworkManagement::WiFi::*;

    /// Alle WLAN-Profile des Rechners lesen. Kennwörter gibt Windows nur heraus, wenn der Benutzer
    /// dazu berechtigt ist (sonst bleibt `password` leer → mit Admin-Rechten erneut lesen).
    pub fn profiles() -> Result<Vec<Wlan>, String> {
        unsafe {
            let mut ver = 0u32;
            let mut h = std::ptr::null_mut();
            if WlanOpenHandle(2, std::ptr::null(), &mut ver, &mut h) != ERROR_SUCCESS { return Err("Kein WLAN-Dienst".into()); }
            let mut out = vec![];
            let mut ifs: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(h, std::ptr::null(), &mut ifs) == ERROR_SUCCESS && !ifs.is_null() {
                let n = (*ifs).dwNumberOfItems as usize;
                let first = (*ifs).InterfaceInfo.as_ptr();
                for i in 0..n {
                    let guid = (*first.add(i)).InterfaceGuid;
                    let mut pl: *mut WLAN_PROFILE_INFO_LIST = std::ptr::null_mut();
                    if WlanGetProfileList(h, &guid, std::ptr::null(), &mut pl) != ERROR_SUCCESS || pl.is_null() { continue; }
                    let pn = (*pl).dwNumberOfItems as usize;
                    let pf = (*pl).ProfileInfo.as_ptr();
                    for j in 0..pn {
                        let name = (*pf.add(j)).strProfileName.as_ptr();
                        let mut xml: windows_sys::core::PWSTR = std::ptr::null_mut();
                        let mut flags = WLAN_PROFILE_GET_PLAINTEXT_KEY;
                        let mut access = 0u32;
                        if WlanGetProfile(h, &guid, name, std::ptr::null(), &mut xml, &mut flags, &mut access) == ERROR_SUCCESS && !xml.is_null() {
                            let len = (0..).take_while(|&k| *xml.add(k) != 0).count();
                            let s = String::from_utf16_lossy(std::slice::from_raw_parts(xml, len));
                            WlanFreeMemory(xml as _);
                            if let Some(w) = parse_profile_xml(&s) { out.push(w); }
                        }
                    }
                    WlanFreeMemory(pl as _);
                }
                WlanFreeMemory(ifs as _);
            }
            WlanCloseHandle(h, std::ptr::null());
            Ok(dedupe(out))
        }
    }

    /// Mit Admin-Rechten (UAC-Abfrage) alle Profile samt Kennwort in einen Ordner exportieren lassen,
    /// lesen und die Dateien sofort überschreiben und löschen.
    pub fn profiles_admin() -> Result<Vec<Wlan>, String> {
        use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
        use windows_sys::Win32::Foundation::CloseHandle;
        let dir = std::env::temp_dir().join(format!("cardfold-wlan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let verb = wide("runas");
        let file = wide("netsh.exe");
        let params = wide(&format!("wlan export profile key=clear folder=\"{}\"", dir.display()));
        let ok = unsafe {
            let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
            sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;
            sei.lpVerb = verb.as_ptr();
            sei.lpFile = file.as_ptr();
            sei.lpParameters = params.as_ptr();
            sei.nShow = 0; // SW_HIDE
            if ShellExecuteExW(&mut sei) == 0 { false } else {
                if !sei.hProcess.is_null() { WaitForSingleObject(sei.hProcess, INFINITE); CloseHandle(sei.hProcess); }
                true
            }
        };
        let mut out = vec![];
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if let Ok(b) = std::fs::read(e.path()) {
                    let s = if b.starts_with(&[0xFF, 0xFE]) {
                        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                        String::from_utf16_lossy(&u)
                    } else { String::from_utf8_lossy(&b).into_owned() };
                    if let Some(w) = parse_profile_xml(&s) { out.push(w); }
                }
                let _ = crate::import::wipe_file(&e.path());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        if !ok { return Err("abgebrochen".into()); }
        Ok(dedupe(out))
    }
}

#[cfg(windows)]
pub use win::{profiles, profiles_admin};
#[cfg(not(windows))]
pub fn profiles() -> Result<Vec<Wlan>, String> { Err("nur unter Windows".into()) }
#[cfg(not(windows))]
pub fn profiles_admin() -> Result<Vec<Wlan>, String> { Err("nur unter Windows".into()) }

// ---- Abgleich mit dem Tresor -----------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum WMatch { New, Same, Differs { uuid: String, title: String }, NoKey }

pub struct WRow { pub w: Wlan, pub m: WMatch, pub take: bool }

pub struct WPlan { pub rows: Vec<WRow> }

impl WPlan {
    pub fn count(&self, f: impl Fn(&WRow) -> bool) -> usize { self.rows.iter().filter(|r| f(r)).count() }
    pub fn new_count(&self) -> usize { self.count(|r| r.m == WMatch::New) }
    pub fn same_count(&self) -> usize { self.count(|r| r.m == WMatch::Same) }
    pub fn differs_count(&self) -> usize { self.count(|r| matches!(r.m, WMatch::Differs { .. })) }
    pub fn nokey_count(&self) -> usize { self.count(|r| r.m == WMatch::NoKey) }
}

pub fn plan(list: Vec<Wlan>, entries: &[Entry]) -> WPlan {
    let rows = list.into_iter().map(|w| {
        let have = entries.iter().find(|e| !e.in_trash && e.type_id == "wifi" && e.get("SSID").map(|s| s == w.ssid).unwrap_or(false));
        let m = match (have, &w.password) {
            (_, None) if w.security != "none" => match have { Some(_) => WMatch::Same, None => WMatch::NoKey },
            (None, _) => WMatch::New,
            (Some(e), p) => if e.get("Password").unwrap_or_default() == p.clone().unwrap_or_default() { WMatch::Same }
                else { WMatch::Differs { uuid: e.uuid.clone(), title: e.title.clone() } },
        };
        WRow { w, m, take: true }
    }).collect();
    WPlan { rows }
}

/// Neuer WLAN-Eintrag aus einem Profil bzw. QR-Code.
pub fn fill(e: &mut Entry, w: &Wlan) {
    if e.title.trim().is_empty() { e.title = w.ssid.clone(); }
    e.set("SSID", &w.ssid);
    if let Some(p) = &w.password { e.set("Password", p); }
    e.set("WiFi Security", &w.security);
    e.set("Hidden Network", if w.hidden { "true" } else { "false" });
}

pub fn build_ops(plan: &WPlan, v: &mut Vault, live: &[Entry], folder: &str) -> (Vec<ImportOp>, usize, usize, usize) {
    let mut ops = vec![];
    let (mut created, mut updated) = (0, 0);
    // Netze ohne Haken bleiben, wie sie sind (zählen als „behalten“).
    let kept = plan.count(|r| matches!(r.m, WMatch::Differs { .. }) && !r.take);
    for r in &plan.rows {
        match &r.m {
            WMatch::Same | WMatch::NoKey => {}
            // Ohne Haken: nicht übernehmen
            WMatch::New | WMatch::Differs { .. } if !r.take => {}
            WMatch::New => {
                let mut e = v.new_entry("wifi");
                fill(&mut e, &r.w);
                e.folder = folder.to_string();
                ops.push(ImportOp { entry: e, write: true, snapshot: false, old_passwords: vec![] });
                created += 1;
            }
            WMatch::Differs { uuid, .. } => {
                // Angehakt: Kennwort aus Windows gilt, das bisherige kommt in den Verlauf
                let Some(mut e) = live.iter().find(|e| &e.uuid == uuid).cloned() else { continue };
                if let Some(p) = &r.w.password { e.set("Password", p); }
                ops.push(ImportOp { entry: e, write: true, snapshot: true, old_passwords: vec![] });
                updated += 1;
            }
        }
    }
    (ops, created, updated, kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_angehakte_netze_werden_uebernommen() {
        let p = std::env::temp_dir().join(format!("cardfold-wlan-auswahl-{}.kdbx", std::process::id()));
        let mut v = Vault::create(&p, "pw", "T").unwrap();
        let netz = |n: &str| Wlan { ssid: n.into(), password: Some("Test-Kennwort 1".into()), security: "wpa2".into(), hidden: false };
        let offen = Wlan { ssid: "Gast".into(), password: None, security: "none".into(), hidden: false };
        let ohne = Wlan { ssid: "Firma".into(), password: None, security: "wpa2".into(), hidden: false };
        let mut plan = plan(vec![netz("Muster-A"), netz("Muster-B"), offen, ohne], &[]);
        assert_eq!(plan.new_count(), 3);
        assert_eq!(plan.nokey_count(), 1);
        plan.rows.iter_mut().find(|r| r.w.ssid == "Muster-B").unwrap().take = false;
        let (ops, neu, upd, kept) = build_ops(&plan, &mut v, &[], "");
        let titel: Vec<&str> = ops.iter().map(|o| o.entry.title.as_str()).collect();
        assert_eq!(titel, ["Muster-A", "Gast"]);
        assert_eq!((neu, upd, kept), (2, 0, 0));
        drop(v);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn qr_hin_und_zurueck() {
        let s = crate::doks::wifi_qr("Muster;Netz", "ab:c\\d", "wpa2", true);
        let w = parse_qr(&s).unwrap();
        assert_eq!(w, Wlan { ssid: "Muster;Netz".into(), password: Some("ab:c\\d".into()), security: "wpa2".into(), hidden: true });
        let g = parse_qr("WIFI:S:Gast;T:nopass;;").unwrap();
        assert_eq!(g.security, "none");
        assert_eq!(g.password, None);
        assert_eq!(parse_qr("WIFI:T:SAE;S:Neu;P:geheim123;;").unwrap().security, "wpa3");
        assert!(parse_qr("https://example.org").is_none());
    }

    #[test]
    fn profil_xml() {
        let x = r#"<?xml version="1.0"?><WLANProfile><name>Heim</name><SSIDConfig><SSID><hex>48656D</hex><name>Heim &amp; Hof</name></SSID><nonBroadcast>true</nonBroadcast></SSIDConfig>
<MSM><security><authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption></authEncryption>
<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>Test-Passwort 123!</keyMaterial></sharedKey></security></MSM></WLANProfile>"#;
        let w = parse_profile_xml(x).unwrap();
        assert_eq!(w.ssid, "Heim & Hof");
        assert_eq!(w.password.as_deref(), Some("Test-Passwort 123!"));
        assert_eq!(w.security, "wpa2");
        assert!(w.hidden);
        let p = x.replace("<protected>false</protected>", "<protected>true</protected>");
        assert_eq!(parse_profile_xml(&p).unwrap().password, None);
        let ent = x.replace("WPA2PSK", "WPA2");
        assert!(parse_profile_xml(&ent).is_none(), "802.1X-Netze ohne Kennwort überspringen");
    }

    #[test]
    fn qr_aus_bild() {
        let code = qrcode::QrCode::new(b"WIFI:T:WPA;S:Testnetz;P:Test-Passwort 123!;;").unwrap();
        let m = code.to_colors();
        let n = code.width();
        let s = 8usize;
        let size = (n + 8) * s;
        let mut g = vec![255u8; size * size];
        for y in 0..n { for x in 0..n {
            if m[y * n + x] == qrcode::Color::Dark { for dy in 0..s { for dx in 0..s { g[((y + 4) * s + dy) * size + (x + 4) * s + dx] = 0; } } }
        } }
        let found = decode_qr_gray(&g, size, size);
        assert_eq!(parse_qr(&found[0]).unwrap().ssid, "Testnetz");
    }
}
