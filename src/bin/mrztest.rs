//! Prüfprogramm für die MRZ-Erkennung: liest eine Bilddatei (PNG/JPEG) und gibt MRZ und Felder aus.
//! Aufruf: mrztest <Bilddatei> [weitere Bilddateien …]
#![allow(dead_code)]
#[path = "../mrz_lesen.rs"] mod mrz_lesen;

fn main() {
    let dateien: Vec<String> = std::env::args().skip(1).collect();
    if dateien.is_empty() {
        eprintln!("Aufruf: mrztest <Bilddatei> [weitere Bilddateien …]");
        std::process::exit(2);
    }
    let mut fehler = 0;
    for d in &dateien {
        let bild = match image::open(d) {
            Ok(b) => b.to_luma8(),
            Err(e) => { eprintln!("{d}: nicht lesbar ({e})"); fehler += 1; continue; }
        };
        let t0 = std::time::Instant::now();
        let t = mrz_lesen::lies_bild(bild.as_raw(), bild.width(), bild.height(), bild.width());
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!("{d} ({}×{}, {ms:.0} ms)", bild.width(), bild.height());
        match t {
            None => { println!("  keine gültige MRZ gefunden"); fehler += 1; }
            Some(t) => {
                for z in &t.zeilen { println!("  {z}"); }
                let f = &t.felder;
                let jahr = { use chrono::Datelike; chrono::Local::now().year() as u32 };
                println!("  Format:              {}", t.format.name());
                println!("  Dokumenttyp:         {}", f.dokumenttyp);
                println!("  Ausstellerstaat:     {}", f.ausstellerstaat);
                println!("  Nummer:              {}", f.nummer);
                println!("  Name:                {}", f.name);
                println!("  Vornamen:            {}", f.vornamen);
                println!("  Staatsangehörigkeit: {}", f.staatsangehoerigkeit);
                println!("  Geburtsdatum:        {} ({})", f.geburtsdatum, mrz_lesen::datum_lesbar(&f.geburtsdatum, false, jahr).unwrap_or_default());
                println!("  Geschlecht:          {}", f.geschlecht);
                println!("  Ablaufdatum:         {} ({})", f.ablaufdatum, mrz_lesen::datum_lesbar(&f.ablaufdatum, true, jahr).unwrap_or_default());
                println!("  Optionale Daten:     {}", f.optionale_daten);
                println!("  Sicherheit:          {:.2}", t.sicherheit);
            }
        }
    }
    std::process::exit(if fehler > 0 { 1 } else { 0 });
}
