//! QR-Codes in der Detailansicht: „QR groß zeigen“ (WLAN, Empfangs-QR, GiroCode, Allzweck),
//! Gästekarte A6 für WLAN und „GiroCode-Karte erstellen“ bei Bankkarten. Nie QR-Codes für Passwörter.

use super::*;
use std::fmt::Write as _;

/// EPC-QR (GiroCode) für eine Überweisung auf dieses Konto (Version 002, BIC optional, ohne Betrag).
pub fn girocode(name: &str, iban: &str, bic: &str) -> Option<String> {
    let iban: String = iban.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    if iban.len() < 15 || !iban.chars().take(2).all(|c| c.is_ascii_alphabetic()) { return None; }
    let name: String = name.trim().chars().take(70).collect();
    if name.is_empty() { return None; }
    let bic: String = bic.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    Some(format!("BCD\n002\n1\nSCT\n{bic}\n{name}\n{iban}\n\n\n\n\n"))
}

/// QR-Code als SVG (quadratisch, weißer Rand).
pub fn qr_svg(data: &str, px: u32) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M).ok()?;
    let n = code.width();
    let q = 4;
    let total = n + 2 * q;
    let mut p = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark { let _ = write!(p, "M{} {}h1v1h-1z", q + i % n, q + i / n); }
    }
    Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\"><rect width=\"{total}\" height=\"{total}\" fill=\"#fff\"/><path d=\"{p}\" fill=\"#000\"/></svg>"))
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// IBAN in Vierergruppen („DE02 1203 …“).
fn iban_groups(iban: &str) -> String {
    let c: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    c.chunks(4).map(|g| g.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// QR-Code als SVG-Pfad in ein Kartenbild (mm), weißes Feld mit runden Ecken.
fn qr_into(d: &mut doks::Doc, x: f64, y: f64, size: f64, data: &str) -> bool {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else { return false };
    let n = code.width();
    let quiet = 2.0;
    let m = size / (n as f64 + 2.0 * quiet);
    d.rect(x, y, size, size, "#ffffff", "rx=\"1.6\"");
    let mut p = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (cx, cy) = (x + (quiet + (i % n) as f64) * m, y + (quiet + (i / n) as f64) * m);
            let _ = write!(p, "M{cx:.3} {cy:.3}h{m:.3}v{m:.3}h-{m:.3}z");
        }
    }
    let _ = write!(d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    true
}

impl App {
    /// Welcher QR-Code zu einem Eintrag gehört (Titel für den Dialog, Inhalt). `None` = kein QR-Code sinnvoll.
    pub(crate) fn qr_of(&self, e: &Entry, t: &CardType) -> Option<(String, String)> {
        let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
        match t.id.as_str() {
            // Firmennetze: kein QR-Code (WIFI:T:WPA2-EAP ist nicht genormt, iPhones lesen ihn nicht)
            "wifi" if !g("SSID").is_empty() && !doks::wifi_enterprise(&g("WiFi Security")) => Some((self.t("qrWifi"), doks::wifi_qr(&g("SSID"), &g("Password"), &g("WiFi Security"), g("Hidden Network") == "true"))),
            "payment_service" if !g("Receive QR").is_empty() => Some((self.t("qrReceive"), g("Receive QR"))),
            "bank_account" => {
                let name = [g("Account Holder"), e.title.clone()].into_iter().find(|s| !s.trim().is_empty()).unwrap_or_default();
                girocode(&name, &g("IBAN"), &g("BIC")).map(|c| (self.t("qrGiro"), c))
            }
            "contact" if !g("Full Name").is_empty() || !e.title.trim().is_empty() => Some((self.t("qrContact"), vcard(e))),
            "general_card" | "membership" | "customer_card" | "frequent_flyer" if !g("Barcode Value").is_empty() && matches!(g("Barcode Format").as_str(), "" | "qr") => Some((self.t("qrCode"), g("Barcode Value"))),
            _ => None,
        }
    }

    /// Bankkonto als Karte (wie Entwurf Paket 2): Bank oben, links Kontoinhaber, IBAN und BIC, rechts der GiroCode
    /// (EPC-QR) zum Überweisen. Diskret: Werte verdeckt, kein QR. Rückseite: Notizen.
    pub(crate) fn giro_svg(&self, e: &Entry, look: &doks::Look, back: bool, masked: bool) -> String {
        use doks::{CARD_H, CARD_W};
        let mut d = doks::Doc::new(CARD_W, CARD_H);
        let cols: Vec<u32> = look.base.iter().map(|c| c & 0xFFFFFF).collect();
        let fill = if cols.len() > 1 { d.gradient(&cols, 135.0) } else { doks::hex(*cols.first().unwrap_or(&0x37474f)) };
        d.rect(0.0, 0.0, CARD_W, CARD_H, &fill, "");
        let ink = doks::hex(look.text);
        let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
        if back {
            d.text(5.0, 10.0, 2.4, 700, &ink, &self.t("field_notes"), "opacity=\"0.8\"");
            for (i, l) in g("Notes").lines().take(9).enumerate() { d.text(5.0, 15.0 + i as f64 * 4.0, 2.4, 500, &ink, l, ""); }
            return d.finish();
        }
        // Kopf: Banklogo, sonst Bankname, sonst Titel
        let bank = if g("Issuer").is_empty() { e.title.trim().to_string() } else { g("Issuer") };
        match &look.logo {
            Some(src) => { let _ = write!(d.body, "<image x=\"5\" y=\"3.6\" width=\"26\" height=\"8\" preserveAspectRatio=\"xMinYMid meet\" xlink:href=\"{}\"/>", esc(src)); }
            None => d.text(5.0, 9.0, 4.0, 800, &ink, &bank, ""),
        }
        let holder = [g("Account Holder"), e.title.trim().to_string()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
        let iban = g("IBAN");
        let code = girocode(&holder, &iban, &g("BIC"));
        let hide = |s: &str| -> String {
            if !masked || s.is_empty() { return s.to_string(); }
            let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
            if c.len() <= 4 { "••••".into() } else { format!("•••• •••• {}", c[c.len() - 4..].iter().collect::<String>()) }
        };
        let label = |k: &str| crate::types::builtin_type("bank_account").and_then(|t| t.field(k)).map(|f| self.field_label(f)).unwrap_or_else(|| k.to_string());
        let mut rows: Vec<(String, String, bool)> = vec![];
        if !holder.is_empty() { rows.push((label("Account Holder"), if masked { "••••••".into() } else { holder.clone() }, false)); }
        if !iban.is_empty() { rows.push((label("IBAN"), hide(&iban_groups(&iban)), true)); }
        for k in ["BIC", "Account Number", "CCI"] {
            let v = g(k);
            if !v.is_empty() && rows.len() < 4 { rows.push((label(k), hide(&v), k != "BIC")); }
        }
        // Mit QR-Code bleibt rechts Platz für Code und Unterschrift (28,9 mm wie im Entwurf).
        let qr = 28.9;
        let has_code = code.is_some();
        let max_w = if has_code { CARD_W - qr - 12.0 } else { CARD_W - 10.0 };
        let mut y = 16.5;
        for (l, v, mono) in &rows {
            d.text(5.0, y, 1.7, 500, &ink, l, "opacity=\"0.78\"");
            let size = if *mono { (max_w / (v.chars().count().max(1) as f64 * 0.62)).clamp(1.9, 2.8) } else { 2.6 };
            d.text(5.0, y + 3.5, size, 700, &ink, v, if *mono { "font-family=\"DejaVu Sans Mono\"" } else { "" });
            y += 8.4;
        }
        if let Some(c) = code {
            let (x, top) = (CARD_W - 4.5 - qr, 12.9);
            if masked {
                d.rect(x, top, qr, qr, "#ffffff", "opacity=\"0.18\" rx=\"1.6\"");
                d.text(x + qr / 2.0, top + qr / 2.0 + 1.0, 2.6, 700, &ink, "QR", "text-anchor=\"middle\" opacity=\"0.7\"");
            } else {
                qr_into(&mut d, x, top, qr, &c);
            }
            d.text(x + qr / 2.0, top + qr + 3.6, 1.85, 500, &ink, &self.t("giroCaption"), "text-anchor=\"middle\" opacity=\"0.85\"");
        }
        d.finish()
    }

    /// Kunden- bzw. Mitgliedskarte mit zeigbarem Code: (Art, Inhalt).
    pub(crate) fn code_zeigbar(&self, e: &Entry, t: &CardType) -> Option<(String, String)> {
        if !codekarte::ist_codekarte(&t.id) { return None; }
        let f = e.get("Barcode Format").map(str::trim).filter(|f| !f.is_empty()).unwrap_or("qr").to_string();
        let v = e.get("Barcode Value")?.trim().to_string();
        codekarte::abspielbar(&f, &v).then_some((f, v))
    }

    /// „Code abspielen“: großes Overlay mit weißem Grund, Code so groß wie das Fenster erlaubt (Module auf
    /// ganze Bildpunkte, 1 : 1 gezeigt), darunter Inhaber und Nummer. false = kein Code zum Zeigen.
    pub(crate) fn code_abspielen(&mut self) -> bool {
        let Some((vi, e)) = self.selected_entry() else { return false };
        let t = self.vaults[vi].type_of(&e.type_id);
        let Some((f, v)) = self.code_zeigbar(&e, &t) else { return false };
        let w = self.w();
        let s = self.scale().max(0.5) as f64;
        let size = w.window().size();
        // Platz für Überschrift, Name, Nummer und Hinweise (wie im Slint-Overlay)
        let aw = (size.width as f64 - 80.0 * s).max(240.0) as u32;
        let ah = (size.height as f64 - 330.0 * s).max(160.0) as u32;
        let Some((svg, hoch)) = codekarte::abspiel_svg(&f, &v, aw, ah) else { return false };
        let breite = if f == "qr" { hoch } else { aw };
        let Some(img) = card::rasterize(&svg, breite, hoch).map(slint::Image::from_rgba8_premultiplied) else { return false };
        let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
        let titel = [g("Issuer"), e.title.trim().to_string()].into_iter().find(|x| !x.is_empty()).unwrap_or_else(|| self.type_name(&t));
        let sub = [g("Product"), if e.title.trim() != titel { e.title.trim().to_string() } else { String::new() }].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
        w.set_code_title(ss(titel));
        w.set_code_sub(ss(sub));
        w.set_code_name(ss(g("Cardholder")));
        w.set_code_number(ss(g(codekarte::nummer_feld(&t.id))));
        w.set_code_image(img);
        w.set_code_w(breite as f32 / s as f32);
        w.set_code_h(hoch as f32 / s as f32);
        w.set_code_open(true);
        true
    }

    /// Im Bearbeiten einer Kunden- bzw. Mitgliedskarte: QR- oder Strichcode aus einer Bilddatei lesen
    /// (Foto der Karte, Bildschirmfoto der Kundenkarten-App). Übernimmt Inhalt und Art, ggf. die Nummer.
    pub(crate) fn ed_code_bild(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("codeFromImage")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg"]).pick_file() else { return };
        let gelesen = std::fs::read(&p).map_err(|_| ()).and_then(|b| code_lesen::lesen_bild(&b));
        let c = match gelesen {
            Ok(Some(c)) => c,
            Ok(None) => { self.snack(self.t("codeNone"), None); return; }
            Err(()) => { self.snack(self.t("imageUnreadable"), None); return; }
        };
        let Some(ed) = self.ed.as_mut() else { return };
        let neu = code_lesen::uebernehmen(&mut ed.work, &c);
        ed.from_qr.extend(neu);
        ed.dirty = true;
        self.ed_rebuild(true);
        self.ed_preview();
        self.snack(self.tf("codeRead", &[("format", strichcode::format_name(c.format))]), None);
    }

    /// QR-Code im Dialog groß zeigen (zum Scannen mit einem anderen Gerät); Kunden- und Mitgliedskarten
    /// zeigen ihren Code im Vollbild („Code abspielen“).
    pub(crate) fn qr_big(&mut self) {
        if self.code_abspielen() { return; }
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let Some((title, data)) = self.qr_of(&e, &t) else { return };
        let Some(svg) = qr_svg(&data, 720) else { return };
        let Some(img) = card::rasterize(&svg, 720, 720).map(slint::Image::from_rgba8_premultiplied) else { return };
        let w = self.w();
        w.set_qr_title(ss(title));
        w.set_qr_sub(ss(if e.title.trim().is_empty() { self.type_name(&t) } else { e.title.clone() }));
        w.set_qr_image(img);
        w.set_qr_open(true);
    }

    /// Gästekarte A6 für ein WLAN: QR-Code, Netzname und Kennwort zum Ausdrucken (Browser-Druck).
    pub(crate) fn guest_card(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let e = crate::verweise::aufgeloest(&self.vaults[vi].live, &e).0;
        let t = self.vaults[vi].type_of(&e.type_id);
        if t.id != "wifi" { return; }
        let Some((_, data)) = self.qr_of(&e, &t) else { return };
        let Some(svg) = qr_svg(&data, 300) else { return };
        let ssid = e.get("SSID").unwrap_or("").to_string();
        let pw = e.get("Password").unwrap_or("").to_string();
        let valid = e.get("Valid Until").unwrap_or("").to_string();
        let html = format!(
            "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>\
@page {{ size: A6 portrait; margin: 8mm; }} body {{ font-family: 'Segoe UI', Arial, sans-serif; margin: 0; color: #111; }}\
.k {{ width: 89mm; margin: 0 auto; text-align: center; }} h1 {{ font-size: 15pt; margin: 2mm 0 4mm; }}\
.qr svg {{ width: 62mm; height: 62mm; }} .l {{ font-size: 8pt; color: #555; margin-top: 3mm; text-transform: uppercase; letter-spacing: .08em; }}\
.v {{ font-size: 13pt; font-weight: 600; word-break: break-all; }} .h {{ font-size: 8pt; color: #555; margin-top: 4mm; }}\
</style></head><body onload=\"window.print()\"><div class=\"k\"><h1>{title}</h1><div class=\"qr\">{svg}</div>\
<div class=\"l\">{l_ssid}</div><div class=\"v\">{ssid}</div>{pw_block}{valid_block}<div class=\"h\">{hint}</div></div></body></html>",
            lang = ["de", "en", "es"].get(self.lang as usize).unwrap_or(&"de"),
            title = esc(&self.t("guestTitle")),
            l_ssid = esc(&self.t("field_ssid")),
            ssid = esc(&ssid),
            pw_block = if pw.is_empty() { String::new() } else { format!("<div class=\"l\">{}</div><div class=\"v\">{}</div>", esc(&self.t("field_password")), esc(&pw)) },
            valid_block = if valid.is_empty() { String::new() } else { format!("<div class=\"l\">{}</div><div class=\"v\">{}</div>", esc(&self.t("field_validUntil")), esc(&valid)) },
            hint = esc(&self.t("guestHint")),
        );
        let p = std::env::temp_dir().join("Cardfold Gästekarte.html");
        match std::fs::write(&p, html) {
            Ok(()) => {
                let _ = std::process::Command::new("explorer").arg(&p).spawn();
                self.snack(self.t("guestOpened"), None);
                // Kennwort nicht im Temp-Ordner liegen lassen.
                Timer::single_shot(Duration::from_secs(120), move || { let _ = import::wipe_file(&p); });
            }
            Err(err) => self.snack(self.tf("saveFailed", &[("error", &err.to_string())]), None),
        }
    }

    /// Verknüpfungen über die IBAN: an der Bankkarte die Konto-Karte mit GiroCode, an der Konto-Karte die Bankkarten
    /// (Bezeichnung, Eintrag, Titel).
    pub(crate) fn giro_links(&self, vi: usize, e: &Entry, t: &CardType) -> Vec<(String, String, String)> {
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        let iban = norm(e.get("IBAN").unwrap_or(""));
        if iban.len() < 15 || !(t.is_payment_card || t.id == "bank_account") { return vec![]; }
        let o = &self.vaults[vi];
        let mut out = vec![];
        for x in o.live.iter().filter(|x| !x.in_trash && x.uuid != e.uuid && norm(x.get("IBAN").unwrap_or("")) == iban) {
            let xt = o.type_of(&x.type_id);
            let label = if t.is_payment_card && x.type_id == "bank_account" { self.t("giroLinkAccount") }
                else if t.id == "bank_account" && xt.is_payment_card { self.t("giroLinkCard") } else { continue };
            let title = if x.title.trim().is_empty() { self.type_name(&xt) } else { x.title.clone() };
            out.push((label, x.uuid.clone(), title));
        }
        out
    }

    /// Bei einer Bankkarte mit IBAN: verknüpfte Konto-Karte mit GiroCode anlegen (Daten aus der Bankkarte).
    pub(crate) fn giro_card(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let iban = e.get("IBAN").or_else(|| e.get("Account")).unwrap_or("").trim().to_string();
        if !t.is_payment_card || iban.len() < 15 { return; }
        let o = &mut self.vaults[vi];
        // Schon vorhanden? Dann nur hinspringen.
        let norm = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        if let Some(have) = o.live.iter().find(|x| !x.in_trash && x.type_id == "bank_account" && norm(x.get("IBAN").unwrap_or("")) == norm(&iban)) {
            let u = have.uuid.clone();
            self.show_entry(vi, &u);
            self.snack(self.t("giroExists"), None);
            return;
        }
        let mut k = o.v.new_entry("bank_account");
        let issuer = e.get("Issuer").unwrap_or("").to_string();
        k.title = if issuer.is_empty() { self.t("type_bank_account") } else { format!("{} {}", self.t("type_bank_account"), issuer) };
        let o = &mut self.vaults[vi];
        k.set("Issuer", &issuer);
        k.set("Account Holder", e.get("Cardholder").unwrap_or(""));
        k.set("IBAN", &iban);
        if let Some(b) = e.get("BIC").or_else(|| e.get("CCI/BIC")) { k.set("BIC", b); }
        k.folder = e.folder.clone();
        k.design = e.design.clone();
        let uuid = k.uuid.clone();
        let r = o.v.upsert(&k);
        let ok = r.is_ok();
        self.after_change(vi, r);
        if ok { self.show_entry(vi, &uuid); self.snack(self.t("giroCreated"), None); }
    }

    /// Eintrag öffnen; steht er nicht in der aktuellen Liste (z. B. Konto-Karte in „Bankkarten“), vorher in seinen Ordner wechseln.
    pub(crate) fn show_entry(&mut self, vi: usize, uuid: &str) {
        let Some(e) = self.entry_at(vi, uuid).cloned() else { return };
        if !self.current_items().0.iter().any(|(v, u)| *v == vi && u == uuid) {
            let p = self.vaults[vi].v.path.clone();
            self.go(Target::Section(p, format!("{}{}", baum_ui::FOLDER_SEC, e.folder)));
        }
        self.tile_clicked(&format!("{vi}::{uuid}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn girocode_format() {
        let c = girocode("Erika Mustermann", "DE02 1203 0000 0000 2020 51", "BYLADEM1001").unwrap();
        assert_eq!(c, "BCD\n002\n1\nSCT\nBYLADEM1001\nErika Mustermann\nDE02120300000000202051\n\n\n\n\n");
        assert!(girocode("", "DE02120300000000202051", "").is_none());
        assert!(girocode("A", "123", "").is_none());
        assert!(qr_svg(&c, 300).unwrap().starts_with("<svg"));
    }
}

/// Kontakt als vCard 3.0 (zum Einlesen mit der Handykamera).
pub fn vcard(e: &Entry) -> String {
    let esc = |s: &str| s.trim().replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace('\n', "\\n");
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    let name = if g("Full Name").is_empty() { e.title.trim().to_string() } else { g("Full Name") };
    // N: Nachname;Vorname – letzter Teil gilt als Nachname
    let teile: Vec<&str> = name.split_whitespace().collect();
    let (nach, vor) = match teile.split_last() { Some((n, v)) => (n.to_string(), v.join(" ")), None => (String::new(), String::new()) };
    let mut v = vec!["BEGIN:VCARD".to_string(), "VERSION:3.0".into(), format!("N:{};{};;;", esc(&nach), esc(&vor)), format!("FN:{}", esc(&name))];
    let mut add = |k: &str, prefix: &str| { let x = g(k); if !x.is_empty() { v.push(format!("{prefix}:{}", esc(&x))); } };
    add("Organization", "ORG");
    add("Job Title", "TITLE");
    add("Phone", "TEL;TYPE=WORK,VOICE");
    add("Mobile", "TEL;TYPE=CELL");
    add("Email", "EMAIL;TYPE=INTERNET");
    add("URL", "URL");
    let adr = g("Address");
    if !adr.is_empty() { v.push(format!("ADR;TYPE=WORK:;;{};;;;", esc(&adr))); }
    v.push("END:VCARD".into());
    v.join("\r\n")
}
