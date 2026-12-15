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

impl App {
    /// Welcher QR-Code zu einem Eintrag gehört (Titel für den Dialog, Inhalt). `None` = kein QR-Code sinnvoll.
    pub(crate) fn qr_of(&self, e: &Entry, t: &CardType) -> Option<(String, String)> {
        let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
        match t.id.as_str() {
            "wifi" if !g("SSID").is_empty() => Some((self.t("qrWifi"), doks::wifi_qr(&g("SSID"), &g("Password"), &g("WiFi Security"), g("Hidden Network") == "true"))),
            "payment_service" if !g("Receive QR").is_empty() => Some((self.t("qrReceive"), g("Receive QR"))),
            "bank_account" => {
                let name = [g("Account Holder"), e.title.clone()].into_iter().find(|s| !s.trim().is_empty()).unwrap_or_default();
                girocode(&name, &g("IBAN"), &g("BIC")).map(|c| (self.t("qrGiro"), c))
            }
            "contact" if !g("Full Name").is_empty() || !e.title.trim().is_empty() => Some((self.t("qrContact"), vcard(e))),
            "general_card" | "membership" if !g("Barcode Value").is_empty() && matches!(g("Barcode Format").as_str(), "" | "qr") => Some((self.t("qrCode"), g("Barcode Value"))),
            _ => None,
        }
    }

    /// QR-Code im Dialog groß zeigen (zum Scannen mit einem anderen Gerät).
    pub(crate) fn qr_big(&mut self) {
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
            self.selected = Some((o.v.path.clone(), u));
            self.detail_back = false;
            self.update_selection();
            self.refresh_detail();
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
        if ok { self.selected = Some((o.v.path.clone(), uuid)); self.detail_back = false; }
        self.after_change(vi, r);
        if ok { self.snack(self.t("giroCreated"), None); }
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
