//! Kartenbild ohne Fenster: Vorder- und Rückseite einer Vorlage als PNG.
//! Aufruf: kartenbild <Design-ID|Design.json> <Ausgabeordner> [Breite]
//!     oder kartenbild <Datei.svg> <Ziel.png> [Breite]
//! Testdaten (keine echten Karten) über Umgebungsvariablen: KB_ISSUER, KB_NUMBER, KB_HOLDER, KB_EXPIRY,
//! KB_CVV, KB_NETWORK, KB_IBAN, KB_PHONE, KB_BANKLOGO (Logo-Name ohne .svg).
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] mod design;
#[path = "../klickfeld.rs"] mod klickfeld;
#[path = "../card.rs"] mod card;
#[path = "../strichcode.rs"] #[allow(dead_code)] mod strichcode;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;

use resvg::tiny_skia;

fn main() {
    let mut args = std::env::args().skip(1);
    let id = args.next().expect("Design-ID oder JSON-Datei");
    let out = std::path::PathBuf::from(args.next().unwrap_or(".".into()));
    let width: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(820.0);
    // Einzelnes SVG (z. B. Logo-Entwurf) als PNG: kartenbild <Datei.svg> <Ziel.png> [Breite]
    if id.ends_with(".svg") {
        let svg = std::fs::read_to_string(&id).expect("SVG lesen");
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).expect("SVG");
        let h = (tree.size().height() * width as f32 / tree.size().width()).ceil() as u32;
        // card::rasterize lädt die Kartenschriften (Kredit, Manrope)
        let buf = card::rasterize(&svg, width as u32, h).expect("Rastern");
        let pix = tiny_skia::Pixmap::from_vec(buf.as_bytes().to_vec(), tiny_skia::IntSize::from_wh(buf.width(), buf.height()).unwrap()).unwrap();
        pix.save_png(&out).expect("PNG schreiben");
        return;
    }
    // Ganze Vorlagenliste: kartenbild <designs.json|banks_xx.json> <Ausgabeordner> [Breite] rendert jedes Produkt darin.
    if id.ends_with(".json") {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&id).expect("Datei")).expect("JSON");
        let mut produkte: Vec<&serde_json::Value> = vec![];
        if let Some(a) = v.as_array() { produkte.extend(a); }
        if let Some(a) = v.get("products").and_then(|p| p.as_array()) { produkte.extend(a); }
        for b in v.get("banks").and_then(|b| b.as_array()).into_iter().flatten() { produkte.extend(b.get("products").and_then(|p| p.as_array()).into_iter().flatten()); }
        if !produkte.is_empty() {
            for p in produkte {
                let Some(d) = p.get("design").and_then(design::CardDesign::from_json) else { eprintln!("ungültig: {}", p.get("product").and_then(|x| x.as_str()).unwrap_or("?")); continue };
                let netz = p.get("network").and_then(|x| x.as_str()).unwrap_or("visa").to_string();
                let stem = d.id.clone();
                karte(d, &stem, &out, width, &netz);
            }
            return;
        }
    }
    let d = if id.ends_with(".json") {
        design::CardDesign::parse(&std::fs::read_to_string(&id).expect("Datei")).expect("Design-JSON")
    } else {
        templates::Templates::load().design_by_id(&id).expect("Vorlage").clone()
    };
    let stem = if id.ends_with(".json") { std::path::Path::new(&id).file_stem().unwrap().to_string_lossy().to_string() } else { id.clone() };
    karte(d, &stem, &out, width, "visa");
}

fn karte(d: design::CardDesign, stem: &str, out: &std::path::Path, width: f64, netz: &str) {
    let env = |k: &str, def: &str| -> Option<String> {
        let v = std::env::var(k).unwrap_or(def.into());
        (!v.is_empty()).then_some(v)
    };
    let face = card::Face {
        issuer: env("KB_ISSUER", "Bank"), number: env("KB_NUMBER", "4111 1111 1111 1111"), holder: env("KB_HOLDER", "ERIKA MUSTERMANN"),
        expiry: env("KB_EXPIRY", "01/30"), cvv: env("KB_CVV", "123"), network: env("KB_NETWORK", netz),
        iban: env("KB_IBAN", ""), phone: env("KB_PHONE", ""), ..Default::default()
    };
    let dir = std::env::var("CARDFOLD_LOGOS").unwrap_or("data/logos".into());
    let f = |n: &str| { let p = format!("{dir}/{n}.svg"); std::path::Path::new(&p).exists().then_some(p) };
    let mut d = d;
    if let Ok(b) = std::env::var("KB_BANKLOGO") { d.bank_logo_ref = Some(format!("asset:logos/{b}.svg")); }
    let logos = card::logos_with(&d, face.network.as_deref(), f);
    // Listenmarke (wie in der Eintragsliste): KB_MARKE=<Ausgabedatei.png>
    if let Ok(m) = std::env::var("KB_MARKE") {
        let src = logos.short.clone().or(logos.bank.clone()).or(logos.network.clone()).expect("Logo");
        let buf = card::logo_mark(&src, 96, 40).expect("Marke");
        let mut px = buf.as_bytes().to_vec();
        for c in px.chunks_mut(4) { let a = c[3] as u32; c[0] = (0x1d * a / 255) as u8; c[1] = (0x24 * a / 255) as u8; c[2] = (0x27 * a / 255) as u8; }
        let pix = tiny_skia::Pixmap::from_vec(px, tiny_skia::IntSize::from_wh(buf.width(), buf.height()).unwrap()).unwrap();
        pix.save_png(&m).unwrap();
        return;
    }
    for (back, side) in [(false, "vorn"), (true, "hinten")] {
        let svg = card::design_to_svg(&d, &face, back, None, &logos, None);
        let o = d.side_orientation(back);
        let (w, h) = card::card_size_px(width, o);
        let buf = card::rasterize(&svg, w.round() as u32, h.round() as u32).expect("Rastern");
        let pix = tiny_skia::Pixmap::from_vec(buf.as_bytes().to_vec(), tiny_skia::IntSize::from_wh(buf.width(), buf.height()).unwrap()).unwrap();
        let p = out.join(format!("{stem} {side}.png"));
        pix.save_png(&p).expect("PNG schreiben");
        if std::env::var("KB_SVG").is_ok() { std::fs::write(out.join(format!("{stem} {side}.svg")), svg).unwrap(); }
        println!("{}", p.display());
    }
}
