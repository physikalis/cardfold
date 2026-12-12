//! Notfallblatt zum Ausdrucken: wo der Tresor liegt, wie man ihn ohne Cardfold öffnet, Sperrnummern.
//! Enthält keine Geheimnisse: kein Passwort, keine vollständigen Kartennummern, keine PINs.

use crate::vault::{Entry, Vault};
use std::fmt::Write as _;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

struct T { title: &'static str, intro: &'static str, where_: &'static str, file: &'static str, backups: &'static str, second: &'static str,
           devices: &'static str, pw: &'static str, pw_hint: &'static str, open: &'static str, open_text: &'static str, block: &'static str,
           block_hint: &'static str, card: &'static str, dom: &'static str, abroad: &'static str, bank: &'static str, none: &'static str,
           made: &'static str }

fn texts(lang: usize) -> T {
    match lang {
        1 => T { title: "Emergency sheet", intro: "Keep this sheet in a safe place (e.g. a safe or deposit box). It contains no passwords and no full card numbers.",
            where_: "Where is the vault?", file: "Vault file", backups: "Automatic backups", second: "Second backup location", devices: "Synchronised devices",
            pw: "Master password", pw_hint: "Write it by hand only if this sheet is kept safely. Without the master password nobody – not even the author of Cardfold – can open the vault.",
            open: "Opening without Cardfold", open_text: "The vault is a normal KeePass file (KDBX 4). It opens with KeePassXC (Windows, Mac, Linux, keepassxc.org) or KeePassDX (Android) and the master password. Cards are entries with fields such as “Card Number” and “CVV”; folders are groups.",
            block: "Blocking numbers", block_hint: "Germany: central blocking hotline 116 116 (from abroad +49 116 116).", card: "Card", dom: "Domestic", abroad: "Abroad", bank: "Bank", none: "no cards stored",  made: "Created" },
        2 => T { title: "Hoja de emergencia", intro: "Guarda esta hoja en un lugar seguro (p. ej. caja fuerte). No contiene contraseñas ni números de tarjeta completos.",
            where_: "¿Dónde está la caja fuerte?", file: "Archivo", backups: "Copias automáticas", second: "Segundo lugar de copia", devices: "Dispositivos sincronizados",
            pw: "Contraseña maestra", pw_hint: "Escríbela a mano solo si guardas la hoja en un lugar seguro. Sin la contraseña maestra nadie puede abrir la caja fuerte.",
            open: "Abrir sin Cardfold", open_text: "La caja fuerte es un archivo KeePass normal (KDBX 4). Se abre con KeePassXC (Windows, Mac, Linux, keepassxc.org) o KeePassDX (Android) y la contraseña maestra. Las tarjetas son entradas con campos como «Card Number» y «CVV»; las carpetas son grupos.",
            block: "Números de bloqueo", block_hint: "Perú: llama al número de tu banco. Alemania: 116 116 (desde el extranjero +49 116 116).", card: "Tarjeta", dom: "Nacional", abroad: "Extranjero", bank: "Banco", none: "no hay tarjetas",  made: "Creada" },
        _ => T { title: "Notfallblatt", intro: "Bewahre dieses Blatt sicher auf (z. B. im Tresor oder Bankschließfach). Es enthält keine Passwörter und keine vollständigen Kartennummern.",
            where_: "Wo liegt der Tresor?", file: "Tresordatei", backups: "Automatische Sicherungen", second: "Zweiter Sicherungsort", devices: "Synchronisierte Geräte",
            pw: "Hauptpasswort", pw_hint: "Nur von Hand eintragen, wenn das Blatt sicher verwahrt wird. Ohne Hauptpasswort kann niemand den Tresor öffnen – auch nicht der Entwickler von Cardfold.",
            open: "Öffnen ohne Cardfold", open_text: "Der Tresor ist eine gewöhnliche KeePass-Datei (KDBX 4). Sie lässt sich mit KeePassXC (Windows, Mac, Linux, keepassxc.org) oder KeePassDX (Android) und dem Hauptpasswort öffnen. Karten sind Einträge mit Feldern wie „Card Number“ und „CVV“, Ordner sind Gruppen.",
            block: "Sperrnummern", block_hint: "Deutschland: Sperr-Notruf 116 116 (aus dem Ausland +49 116 116).", card: "Karte", dom: "Inland", abroad: "Ausland", bank: "Bank", none: "keine Karten gespeichert",  made: "Erstellt" },
    }
}

/// HTML-Seite des Notfallblatts.
pub fn sheet_html(v: &Vault, live: &[Entry], lang: usize, backup_dir: &str, second: Option<&str>) -> String {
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
</style></head><body>", ["de", "en", "es"][lang.min(2)], esc(t.title), esc(&v.name()));
    let _ = write!(h, "<h1>{} – {}</h1><p class=\"muted\">{}: {} · {}</p>", esc(t.title), esc(&v.name()), t.made, chrono::Local::now().format("%d.%m.%Y"), esc(t.intro));
    let _ = write!(h, "<h2>{}</h2><table><tr><td>{}</td><td><code>{}</code></td></tr><tr><td>{}</td><td><code>{}</code></td></tr>",
        t.where_, t.file, esc(&v.path.display().to_string()), t.backups, esc(backup_dir));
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
