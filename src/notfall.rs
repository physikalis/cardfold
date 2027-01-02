//! Notfallblatt zum Ausdrucken: wo der Tresor liegt, wie man ihn ohne Cardfold öffnet, Sperrnummern.
//! Enthält keine Geheimnisse: kein Passwort, keine vollständigen Kartennummern, keine PINs.

use crate::vault::{Entry, Vault};
use std::fmt::Write as _;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// Texte des Blatts, schon HTML-maskiert (Sprachdateien sind fremde Daten).
struct T { title: String, intro: String, where_: String, file: String, backups: String, second: String,
           devices: String, pw: String, pw_hint: String, open: String, open_text: String, block: String,
           block_hint: String, card: String, dom: String, abroad: String, bank: String, none: String,
           made: String }

fn texts(lang: usize) -> T {
    let t = |k: &str| esc(&crate::i18n::tr(k, lang));
    T { title: t("sheetTitle"), intro: t("sheetIntro"), where_: t("sheetWhere"), file: t("sheetFile"), backups: t("sheetBackups"), second: t("sheetSecond"), devices: t("sheetDevices"), pw: t("sheetPw"), pw_hint: t("sheetPwHint"), open: t("sheetOpen"), open_text: t("sheetOpenText"), block: t("sheetBlock"), block_hint: t("sheetBlockHint"), card: t("sheetCard"), dom: t("sheetDomestic"), abroad: t("sheetAbroad"), bank: t("sheetBank"), none: t("sheetNone"), made: t("sheetMade") }
}

/// HTML-Seite des Notfallblatts.
pub fn sheet_html(v: &Vault, live: &[Entry], lang: usize, datei: &str, backup_dir: &str, second: Option<&str>) -> String {
    let t = texts(lang);
    let mut h = String::new();
    let _ = write!(h, "<!DOCTYPE html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{} – {}</title><style>
@page {{ size: A4; margin: 16mm; }}
body {{ font-family: 'Segoe UI', Arial, sans-serif; font-size: 11pt; color: #111; max-width: 180mm; margin: 0 auto; }}
h1 {{ font-size: 20pt; margin: 0 0 2mm; }} h2 {{ font-size: 13pt; margin: 6mm 0 2mm; border-bottom: 1px solid #999; }}
.muted {{ color: #555; font-size: 9.5pt; }} td, th {{ text-align: left; padding: 1.2mm 2mm; vertical-align: top; }}
table {{ border-collapse: collapse; width: 100%; }} tr + tr td {{ border-top: 1px solid #ddd; }}
.line {{ border-bottom: 1px solid #333; height: 9mm; }} code {{ font-family: Consolas, monospace; font-size: 9.5pt; word-break: break-all; }}
@media screen {{ body {{ margin: 10mm auto; }} }}
</style></head><body>", esc(&crate::i18n::code(lang)), t.title, esc(&v.name()));
    let _ = write!(h, "<h1>{} – {}</h1><p class=\"muted\">{}: {} · {}</p>", t.title, esc(&v.name()), t.made, chrono::Local::now().format(crate::i18n::datumsformat(lang)), t.intro);
    let _ = write!(h, "<h2>{}</h2><table><tr><td>{}</td><td><code>{}</code></td></tr><tr><td>{}</td><td><code>{}</code></td></tr>",
        t.where_, t.file, esc(datei), t.backups, esc(backup_dir));
    if let Some(s) = second.filter(|s| !s.trim().is_empty()) { let _ = write!(h, "<tr><td>{}</td><td><code>{}</code></td></tr>", t.second, esc(s)); }
    let mut devs: Vec<String> = v.sync_members().iter().filter(|m| m.active()).map(|m| m.name.clone()).collect();
    devs.sort(); devs.dedup();
    if !devs.is_empty() { let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", t.devices, esc(&devs.join(", "))); }
    h.push_str("</table>");
    let _ = write!(h, "<h2>{}</h2><div class=\"line\"></div><div class=\"line\"></div><p class=\"muted\">{}</p>", t.pw, t.pw_hint);
    let _ = write!(h, "<h2>{}</h2><p>{}</p>", t.open, t.open_text);
    let _ = write!(h, "<h2>{}</h2><p class=\"muted\">{}</p>", t.block, t.block_hint);
    let mut cards: Vec<&Entry> = live.iter().filter(|e| e.get("Card Number").is_some() || e.get("Block Hotline Domestic").is_some() || e.get("Bank Block Number").is_some()).collect();
    cards.sort_by_key(|e| e.title.to_lowercase());
    if cards.is_empty() { let _ = write!(h, "<p>{}</p>", t.none); } else {
        let _ = write!(h, "<table><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr>", t.card, t.dom, t.abroad, t.bank);
        for e in cards {
            let digits: String = e.get("Card Number").unwrap_or("").chars().filter(|c| c.is_ascii_digit()).collect();
            let last4 = if digits.len() >= 4 { format!(" · •••• {}", &digits[digits.len() - 4..]) } else { String::new() };
            let issuer = e.get("Issuer").map(|i| format!("<br><span class=\"muted\">{}</span>", esc(i))).unwrap_or_default();
            let g = |k: &str| esc(e.get(k).unwrap_or("–"));
            let _ = write!(h, "<tr><td>{}{}{}</td><td>{}</td><td>{}</td><td>{}</td></tr>", esc(&e.title), last4, issuer, g("Block Hotline Domestic"), g("Block Hotline Abroad"), g("Bank Block Number"));
        }
        h.push_str("</table>");
    }
    h.push_str("<script>window.addEventListener('load',()=>setTimeout(()=>window.print(),300));</script></body></html>");
    h
}
