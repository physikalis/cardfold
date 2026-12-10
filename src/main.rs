//! Cardfold-Prototyp in Rust + Slint.
//!
//! Zweck: messen, ob eine Rust-Fassung deutlich weniger Speicher braucht und
//! schneller entsperrt als die Flutter-Fassung. Liest denselben KDBX-4-Tresor.
//!
//! Aufruf:
//!   cardfold-rs [tresor.kdbx]                 Fenster mit Entsperrdialog
//!   cardfold-rs --bench tresor.kdbx           nur Entsperrzeit messen (Passwort aus CARDFOLD_PW)
//! Mit gesetztem CARDFOLD_PW entsperrt das Fenster sofort (für Speichermessungen).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use keepass::{Database, DatabaseKey};
use serde_json::Value;
use slint::{Color, Image, Model, ModelRc, SharedString, VecModel};

slint::include_modules!();

const W: f64 = 85.6;
const H: f64 = 53.98;

/// Rohdaten einer Karte, threadsicher (ohne Slint-Typen).
#[derive(Clone)]
struct RawCard {
    title: String,
    network: String,
    pan: String,
    holder: String,
    expiry: String,
    cvv: String,
    issuer: String,
    design: Value,
}

fn open_vault(path: &Path, password: &str) -> Result<(Vec<RawCard>, u128), String> {
    let start = Instant::now();
    let mut file = std::fs::File::open(path).map_err(|e| format!("Datei lässt sich nicht öffnen: {e}"))?;
    let db = Database::open(&mut file, DatabaseKey::new().with_password(password))
        .map_err(|e| format!("Entsperren fehlgeschlagen: {e}"))?;
    let ms = start.elapsed().as_millis();
    let trash = db.recycle_bin().map(|g| g.id());
    let mut cards = Vec::new();
    for e in db.iter_all_entries() {
        if trash.is_some() && Some(e.parent().id()) == trash {
            continue;
        }
        let Some(design) = e.get("Cardfold Design") else { continue };
        let pan = e.get("Card Number").unwrap_or("").to_string();
        if pan.is_empty() {
            continue;
        }
        cards.push(RawCard {
            title: e.get_title().unwrap_or("").to_string(),
            network: e.get("Network").unwrap_or("").to_string(),
            pan,
            holder: e.get("Cardholder").unwrap_or("").to_string(),
            expiry: e.get("Expiry").unwrap_or("").to_string(),
            cvv: e.get("CVV").unwrap_or("").to_string(),
            issuer: e.get("Issuer").unwrap_or("").to_string(),
            design: serde_json::from_str(design).unwrap_or(Value::Null),
        });
    }
    cards.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok((cards, ms))
}

// ---- Design ------------------------------------------------------------------

fn color(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0xFF888888);
    let v = if h.len() == 6 { 0xFF00_0000 | v } else { v };
    Color::from_argb_u8((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn mix(a: Color, b: Color) -> Color {
    let m = |x: u8, y: u8| ((x as u16 + y as u16) / 2) as u8;
    Color::from_argb_u8(m(a.alpha(), b.alpha()), m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// Verlauf auf drei Stützfarben verdichten (Anfang, Mitte, Ende).
fn gradient(spec: &Value) -> Grad {
    let cols: Vec<Color> = spec["colors"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| c.as_str()).map(color).collect())
        .unwrap_or_default();
    let angle = spec["angle"].as_f64().unwrap_or(135.0) as f32;
    let (c0, c1, c2) = match cols.len() {
        0 => {
            let g = Color::from_rgb_u8(80, 80, 80);
            (g, g, g)
        }
        1 => (cols[0], cols[0], cols[0]),
        2 => (cols[0], mix(cols[0], cols[1]), cols[1]),
        n if n % 2 == 1 => (cols[0], cols[n / 2], cols[n - 1]),
        n => (cols[0], mix(cols[n / 2 - 1], cols[n / 2]), cols[n - 1]),
    };
    Grad { angle, c0, c1, c2 }
}

fn num(v: f64) -> String {
    format!("{:.2}", v)
}

/// Umriss einer Formebene als SVG-Pfad in mm, gleiche Auslegung wie in card_geometry.dart.
fn shape_path(s: &Value) -> String {
    let p = s["position"].as_f64().unwrap_or(0.5).clamp(-0.5, 1.5);
    let z = s["size"].as_f64().unwrap_or(0.3).clamp(0.0, 3.0);
    let m = s["mirror"].as_bool().unwrap_or(false);
    let (w, h) = (W, H);
    let mx = |x: f64| if m { w - x } else { x };
    match s["kind"].as_str().unwrap_or("none") {
        "curve" => {
            let (yc, hub) = (h * p, h * z);
            let (yl, yr) = (yc + hub / 2.0, yc - hub / 2.0);
            format!(
                "M{} {} C{} {} {} {} {} {} L{} {} L{} {} Z",
                num(mx(-1.0)), num(yl), num(mx(w * 0.38)), num(yl), num(mx(w * 0.58)), num(yr), num(mx(w + 1.0)), num(yr),
                num(mx(w + 1.0)), num(h + 1.0), num(mx(-1.0)), num(h + 1.0)
            )
        }
        "wave" => {
            let (yc, a) = (h * p, h * z * if m { -1.0 } else { 1.0 });
            let q = (w + 2.0) / 4.0;
            format!(
                "M-1 {y} Q{} {} {} {y} Q{} {} {} {y} L{} {} L-1 {} Z",
                num(-1.0 + q), num(yc - 2.0 * a), num(-1.0 + 2.0 * q),
                num(-1.0 + 3.0 * q), num(yc + 2.0 * a), num(w + 1.0),
                num(w + 1.0), num(h + 1.0), num(h + 1.0),
                y = num(yc)
            )
        }
        "split" => {
            let (y, hh) = (h * p, h * z);
            let top = if m { y - hh } else { y };
            format!("M-1 {} H{} V{} H-1 Z", num(top), num(w + 1.0), num(top + hh))
        }
        "diagonal" => {
            let (cx, sw, dx) = (w * p, w * z, h * 0.5 * if m { -1.0 } else { 1.0 });
            format!(
                "M{} -1 L{} -1 L{} {} L{} {} Z",
                num(cx - sw / 2.0 + dx), num(cx + sw / 2.0 + dx), num(cx + sw / 2.0 - dx), num(h + 1.0),
                num(cx - sw / 2.0 - dx), num(h + 1.0)
            )
        }
        "band" => format!("M{} -1 h{} V{} h{} Z", num(w * p - w * z / 2.0), num(w * z), num(h + 1.0), num(-w * z)),
        "arc" => circle(w * p, if m { 0.0 } else { h }, h * z),
        "circle" => circle(w * p, h / 2.0, h * z / 2.0),
        _ => String::new(),
    }
}

fn circle(cx: f64, cy: f64, r: f64) -> String {
    format!(
        "M{} {} a{r} {r} 0 1 0 {} 0 a{r} {r} 0 1 0 {} 0 Z",
        num(cx - r), num(cy), num(2.0 * r), num(-2.0 * r),
        r = num(r)
    )
}

fn finish(kind: &str) -> i32 {
    match kind {
        "gloss" => 1,
        "metallic" => 2,
        "holographic" => 3,
        _ => 0,
    }
}

fn mask(pan: &str) -> String {
    let d: String = pan.chars().filter(|c| c.is_ascii_digit()).collect();
    let last = &d[d.len().saturating_sub(4)..];
    format!("•••• •••• •••• {last}")
}

fn group(pan: &str, network: &str) -> String {
    let d: Vec<char> = pan.chars().filter(|c| c.is_ascii_digit()).collect();
    let sizes: &[usize] = if network == "amex" || d.len() == 15 {
        &[4, 6, 5]
    } else if d.len() == 14 {
        &[4, 6, 4]
    } else {
        &[4, 4, 4, 4, 4]
    };
    let mut out = Vec::new();
    let mut i = 0;
    for s in sizes {
        if i >= d.len() {
            break;
        }
        let e = (i + s).min(d.len());
        out.push(d[i..e].iter().collect::<String>());
        i = e;
    }
    out.join(" ")
}

struct Logos {
    dir: Option<PathBuf>,
}

impl Logos {
    fn find() -> Self {
        let candidates = [
            std::env::var("CARDFOLD_LOGOS").ok().map(PathBuf::from),
            Some(PathBuf::from(r"D:\icke\softwareprojekte\cardfold\assets\brand\logos")),
        ];
        Logos { dir: candidates.into_iter().flatten().find(|p| p.is_dir()) }
    }
    fn load(&self, name: &str) -> Option<Image> {
        let p = self.dir.as_ref()?.join(format!("{name}.svg"));
        if !p.is_file() {
            return None;
        }
        Image::load_from_path(&p).ok()
    }
}

fn bank_id(design_id: &str) -> Option<&str> {
    let mut it = design_id.split('.');
    match (it.next(), it.next(), it.next()) {
        (Some("bank"), Some(b), Some(_)) => Some(match b {
            "easybank-de" => "easybank",
            "amex-de" => "amex",
            "diners-pe" => "diners",
            x => x,
        }),
        _ => None,
    }
}

fn to_card(r: &RawCard, revealed: bool, logos: &Logos) -> CardData {
    let d = &r.design;
    let shapes: Vec<&Value> = d["shapes"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let shape = |i: usize| -> (SharedString, Grad, f32) {
        match shapes.get(i) {
            Some(s) => (shape_path(s).into(), gradient(&s["fill"]), s["opacity"].as_f64().unwrap_or(1.0) as f32),
            None => (SharedString::new(), Grad::default(), 0.0),
        }
    };
    let (s1p, s1f, s1o) = shape(0);
    let (s2p, s2f, s2o) = shape(1);
    let text_color = color(d["textColor"].as_str().unwrap_or("#FFFFFFFF"));
    let light = (text_color.red() as u32 + text_color.green() as u32 + text_color.blue() as u32) > 380;
    let bank = bank_id(d["id"].as_str().unwrap_or("")).and_then(|b| logos.load(b));
    let net = logos.load(&r.network);
    let issuer = if !r.issuer.is_empty() { r.issuer.clone() } else { r.title.clone() };
    CardData {
        title: r.title.clone().into(),
        base: gradient(&d["base"]),
        s1_path: s1p,
        s1_fill: s1f,
        s1_opacity: s1o,
        s2_path: s2p,
        s2_fill: s2f,
        s2_opacity: s2o,
        finish: finish(d["finish"].as_str().unwrap_or("matte")),
        text_color,
        shadow_color: if light { Color::from_argb_u8(0x99, 0, 0, 0) } else { Color::from_argb_u8(0x66, 255, 255, 255) },
        embossed: d["textStyle"].as_str().unwrap_or("embossed") == "embossed",
        number: if revealed { group(&r.pan, &r.network) } else { mask(&r.pan) }.into(),
        holder: r.holder.to_uppercase().into(),
        expiry: r.expiry.clone().into(),
        cvv: r.cvv.clone().into(),
        revealed,
        chip: match d["chip"].as_str().unwrap_or("gold") {
            "gold" => 0,
            "silver" => 1,
            _ => 2,
        },
        issuer: issuer.into(),
        has_bank_logo: bank.is_some(),
        bank_logo: bank.unwrap_or_default(),
        has_net_logo: net.is_some(),
        net_logo: net.unwrap_or_default(),
        network: r.network.to_uppercase().replace('_', " ").into(),
    }
}

// ---- Programm ----------------------------------------------------------------

type OpenResult = Result<(Vec<RawCard>, u128), String>;

fn main() -> Result<(), slint::PlatformError> {
    let t0 = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.first().map(String::as_str) == Some("--bench") {
        let path = PathBuf::from(args.get(1).expect("Pfad zum Tresor fehlt"));
        let pw = std::env::var("CARDFOLD_PW").expect("CARDFOLD_PW fehlt");
        for _ in 0..3 {
            match open_vault(&path, &pw) {
                Ok((cards, ms)) => println!("entsperrt in {ms} ms, {} Karten", cards.len()),
                Err(e) => println!("{e}"),
            }
        }
        return Ok(());
    }

    let path = args.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("Testtresor.kdbx"));
    let ui = AppWindow::new()?;
    ui.set_vault_name(path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default().into());

    let raw: Rc<RefCell<Vec<RawCard>>> = Rc::default();
    let model: Rc<VecModel<CardData>> = Rc::new(VecModel::default());
    let logos = Rc::new(Logos::find());
    let timer = Rc::new(slint::Timer::default());
    ui.set_cards(ModelRc::from(model.clone()));

    // Entsperren in einem eigenen Thread, damit das Fenster bedienbar bleibt;
    // das Ergebnis holt ein Zeitgeber im UI-Thread ab (Slint-Typen sind nicht Send).
    let start_unlock: Rc<dyn Fn(String)> = {
        let weak = ui.as_weak();
        let (path, raw, model, logos, timer) = (path.clone(), raw.clone(), model.clone(), logos.clone(), timer.clone());
        Rc::new(move |pw: String| {
            let ui = weak.unwrap();
            ui.set_busy(true);
            ui.set_status("".into());
            let (tx, rx) = std::sync::mpsc::channel::<OpenResult>();
            let p = path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(open_vault(&p, &pw));
            });
            let weak = ui.as_weak();
            let (raw, model, logos, t2) = (raw.clone(), model.clone(), logos.clone(), timer.clone());
            timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(20), move || {
                let Ok(res) = rx.try_recv() else { return };
                t2.stop();
                let ui = weak.unwrap();
                ui.set_busy(false);
                match res {
                    Ok((cards, ms)) => {
                        let t = Instant::now();
                        model.set_vec(cards.iter().map(|c| to_card(c, false, &logos)).collect::<Vec<_>>());
                        *raw.borrow_mut() = cards;
                        ui.set_unlocked(true);
                        ui.set_status(
                            format!("Entsperrt in {ms} ms (Argon2 + Entschlüsseln), Karten aufgebaut in {} ms", t.elapsed().as_millis())
                                .into(),
                        );
                    }
                    Err(e) => ui.set_status(e.into()),
                }
            });
        })
    };
    ui.on_unlock({
        let f = start_unlock.clone();
        move |pw| f(pw.to_string())
    });
    ui.on_toggle({
        let (raw, model, logos) = (raw.clone(), model.clone(), logos.clone());
        move |i| {
            let i = i as usize;
            let Some(cur) = model.row_data(i) else { return };
            if let Some(r) = raw.borrow().get(i) {
                model.set_row_data(i, to_card(r, !cur.revealed, &logos));
            }
        }
    });

    if let Ok(pw) = std::env::var("CARDFOLD_PW") {
        start_unlock(pw);
    }
    eprintln!("Fenster bereit nach {} ms", t0.elapsed().as_millis());
    ui.run()
}
