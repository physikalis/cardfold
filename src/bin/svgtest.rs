//! Rendertest der portierten Kartengrafik (Vorlage vorn/hinten nebeneinander).
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] mod design;
#[path = "../card.rs"] mod card;
#[path = "../strichcode.rs"] #[allow(dead_code)] mod strichcode;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;

slint::slint! {
    export component T inherits Window {
        in property <[image]> imgs;
        background: #1d2427;
        preferred-width: 1740px; preferred-height: 600px;
        HorizontalLayout { padding: 20px; spacing: 30px; alignment: start;
            for i in imgs: Image { source: i; width: self.source.width * 1px; height: self.source.height * 1px; }
        }
    }
}
fn main() {
    let id = std::env::args().nth(1).unwrap_or("bank.traderepublic.mirror".into());
    let t = templates::Templates::load();
    let d = t.design_by_id(&id).expect("Vorlage").clone();
    let face = card::Face { issuer: Some("Trade Republic".into()), number: Some("4111 1111 1111 1111".into()), holder: Some("ERIKA MUSTERFRAU".into()),
        expiry: Some("01/30".into()), cvv: Some("123".into()), network: Some("visa".into()), ..Default::default() };
    let dir = std::env::var("CARDFOLD_LOGOS").unwrap_or(r"D:\icke\softwareprojekte\cardfold\assets\brand\logos".into());
    let bank = id.split('.').nth(1).unwrap_or("");
    let f = |n: &str| { let p = format!("{dir}/{n}.svg"); std::path::Path::new(&p).exists().then_some(p) };
    let logos = card::Logos { bank: f(bank), network: f("visa"), ..Default::default() };
    let t0 = std::time::Instant::now();
    let imgs: Vec<slint::Image> = [false, true].iter().map(|b| card::render(&d, &face, *b, None, &logos, None, 820.0)).collect();
    eprintln!("Rendern beider Seiten: {:?}", t0.elapsed());
    if std::env::var("SVG_OUT").is_ok() { std::fs::write("vorn.svg", card::design_to_svg(&d, &face, false, None, &logos, None)).unwrap(); }
    // Ohne Fenster: beide Seiten als rohes RGBA (vormultipliziert) in RAW_OUT schreiben, Name <id>_<seite>_<b>x<h>.rgba
    if let Ok(dir) = std::env::var("RAW_OUT") {
        let (w, h) = (820u32, (820.0 / 1.5858f64).round() as u32);
        for (b, side) in [(false, "vorn"), (true, "hinten")] {
            let svg = card::design_to_svg(&d, &face, b, None, &logos, None);
            let buf = card::rasterize(&svg, w, h).expect("Rastern");
            std::fs::write(format!("{dir}/{id}_{side}_{w}x{h}.rgba"), buf.as_bytes()).unwrap();
        }
        return;
    }
    let w = T::new().unwrap();
    w.set_imgs(std::rc::Rc::new(slint::VecModel::from(imgs)).into());
    w.run().unwrap();
}
