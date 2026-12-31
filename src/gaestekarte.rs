//! Gästekarte A6 zum Ausdrucken: Netzname, Kennwort und QR-Code eines WLAN-Eintrags (PC, Android, iOS).

use crate::vault::Entry;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// Druckseite zum WLAN-Eintrag `e` (Verweise aufgelöst); `svg` = fertiger QR-Code.
pub fn html(e: &Entry, svg: &str, lang: usize) -> String {
    let t = |k: &str| esc(&crate::i18n::tr(k, lang));
    let zeile = |k: &str, feld: &str| {
        let v = e.get(feld).unwrap_or("");
        if v.is_empty() { String::new() } else { format!("<div class=\"l\">{}</div><div class=\"v\">{}</div>", t(k), esc(v)) }
    };
    format!(
        "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>\
@page {{ size: A6 portrait; margin: 8mm; }} body {{ font-family: 'Segoe UI', Arial, sans-serif; margin: 0; color: #111; }}\
.k {{ width: 89mm; margin: 0 auto; text-align: center; }} h1 {{ font-size: 15pt; margin: 2mm 0 4mm; }}\
.qr svg {{ width: 62mm; height: 62mm; }} .l {{ font-size: 8pt; color: #555; margin-top: 3mm; text-transform: uppercase; letter-spacing: .08em; }}\
.v {{ font-size: 13pt; font-weight: 600; word-break: break-all; }} .h {{ font-size: 8pt; color: #555; margin-top: 4mm; }}\
</style></head><body onload=\"window.print()\"><div class=\"k\"><h1>{title}</h1><div class=\"qr\">{svg}</div>\
{ssid}{pw}{gueltig}<div class=\"h\">{hint}</div></div></body></html>",
        lang = esc(&crate::i18n::code(lang)), title = t("guestTitle"), ssid = zeile("field_ssid", "SSID"), pw = zeile("field_password", "Password"),
        gueltig = zeile("field_validUntil", "Valid Until"), hint = t("guestHint"),
    )
}
