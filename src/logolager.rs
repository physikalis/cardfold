//! Logos und Kartenmotive bleiben gepackt; ausgepackt wird nur, was eine Karte wirklich zeigt.
//!
//! Importierte Logos liegen in `logos.paket`: Kopf, Inhaltsverzeichnis, danach jedes Bild einzeln
//! komprimiert. So lässt sich ein einzelnes Logo lesen, ohne die ganze Datei zu entpacken. Eingebaute Logos
//! stecken im Programm. `logo_datei` sucht ein Logo im Logoordner und holt es sonst aus dem Paket oder dem
//! Programm dorthin.
//!
//! ```text
//! cardfold-logos 2
//! stand: 2026-12-28T10:00
//! quelle: logos_alle.svg
//! teile: 2
//! <Anfang> <gepackt> <Länge> muster.svg
//! <Anfang> <gepackt> <Länge> zweites.svg
//! …Daten…
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub const KOPF: &str = "cardfold-logos 2";
/// So viele ausgepackte Logos dürfen liegen bleiben, sonst räumt der nächste Start auf (Vorschauen im Editor).
const HOECHSTENS_AUSGEPACKT: usize = 300;

pub type Eingebaut = &'static [(&'static str, &'static [u8])];

#[derive(Clone, Copy)]
struct Teil { anfang: u64, gepackt: usize, laenge: usize }

/// Inhaltsverzeichnis eines Logo-Pakets; die Bilder bleiben in der Datei.
pub struct Lager { datei: PathBuf, pub stand: String, pub quelle: String, daten_ab: u64, teile: BTreeMap<String, Teil> }

fn kaputt() -> std::io::Error { std::io::Error::from(std::io::ErrorKind::InvalidData) }

impl Lager {
    pub fn oeffnen(datei: &Path) -> Option<Lager> {
        let f = File::open(datei).ok()?;
        let gross = f.metadata().ok()?.len();
        let mut r = BufReader::new(f);
        let mut daten_ab = 0u64;
        let mut zeile = || -> Option<String> {
            let mut z = vec![];
            // Keine Zeile ist länger; eine fremde Datei ohne Umbrüche wird so nicht ganz eingelesen.
            r.by_ref().take(2048).read_until(b'\n', &mut z).ok()?;
            daten_ab += z.len() as u64;
            if z.pop() != Some(b'\n') { return None; }
            String::from_utf8(z).ok()
        };
        if zeile()? != KOPF { return None; }
        let stand = zeile()?.strip_prefix("stand: ")?.to_string();
        let quelle = zeile()?.strip_prefix("quelle: ")?.to_string();
        let n: usize = zeile()?.strip_prefix("teile: ")?.parse().ok()?;
        let mut teile = BTreeMap::new();
        for _ in 0..n {
            let z = zeile()?;
            let mut t = z.splitn(4, ' ');
            let teil = Teil { anfang: t.next()?.parse().ok()?, gepackt: t.next()?.parse().ok()?, laenge: t.next()?.parse().ok()? };
            teile.insert(t.next()?.to_string(), teil);
        }
        let passt = |t: &Teil| t.anfang.checked_add(t.gepackt as u64).and_then(|e| e.checked_add(daten_ab)).is_some_and(|e| e <= gross);
        if !teile.values().all(passt) { return None; }
        Some(Lager { datei: datei.to_path_buf(), stand, quelle, daten_ab, teile })
    }

    pub fn namen(&self) -> impl Iterator<Item = &str> { self.teile.keys().map(String::as_str) }

    fn roh(&self, f: &mut File, t: Teil) -> std::io::Result<Vec<u8>> {
        f.seek(SeekFrom::Start(self.daten_ab + t.anfang))?;
        let mut b = vec![0; t.gepackt];
        f.read_exact(&mut b)?;
        Ok(b)
    }

    fn auspacken(&self, f: &mut File, t: Teil) -> std::io::Result<Vec<u8>> {
        let mut aus = Vec::with_capacity(t.laenge.min(1 << 20));
        flate2::read::DeflateDecoder::new(self.roh(f, t)?.as_slice()).take(t.laenge as u64 + 1).read_to_end(&mut aus)?;
        if aus.len() != t.laenge { return Err(kaputt()); }
        Ok(aus)
    }

    /// Ein einzelnes Logo lesen (`name` mit „.svg“).
    pub fn lesen(&self, name: &str) -> Option<Vec<u8>> {
        let t = *self.teile.get(name)?;
        self.auspacken(&mut File::open(&self.datei).ok()?, t).ok()
    }

    /// Alle Logos lesen.
    pub fn alle(&self) -> std::io::Result<Vec<(String, String)>> {
        let mut f = File::open(&self.datei)?;
        self.teile.iter().map(|(n, t)| Ok((n.clone(), String::from_utf8(self.auspacken(&mut f, *t)?).map_err(|_| kaputt())?))).collect()
    }
}

/// Paketdatei aus den bisherigen (schon komprimierten) und den neuen Logos; gleicher Name ersetzt.
/// `None`: Alles zusammen wäre ausgepackt größer als `hoechstens`.
pub fn packen(bisher: Option<&Lager>, stand: &str, quelle: &str, neu: &[(String, String)], hoechstens: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut teile: BTreeMap<&str, (Vec<u8>, usize)> = BTreeMap::new();
    if let Some(l) = bisher {
        let mut f = File::open(&l.datei)?;
        for (n, t) in l.teile.iter().filter(|(n, _)| !neu.iter().any(|(m, _)| m == *n)) { teile.insert(n, (l.roh(&mut f, *t)?, t.laenge)); }
    }
    for (n, text) in neu {
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
        z.write_all(text.as_bytes())?;
        teile.insert(n, (z.finish()?, text.len()));
    }
    if teile.values().map(|(_, l)| l).sum::<usize>() > hoechstens { return Ok(None); }
    let mut out = format!("{KOPF}\nstand: {stand}\nquelle: {quelle}\nteile: {}\n", teile.len()).into_bytes();
    let mut anfang = 0;
    for (n, (b, laenge)) in &teile {
        writeln!(out, "{anfang} {} {laenge} {n}", b.len())?;
        anfang += b.len();
    }
    for (b, _) in teile.values() { out.extend_from_slice(b); }
    Ok(Some(out))
}

// ---- Logoordner ------------------------------------------------------------------------

struct Ordner { eingebaut: Eingebaut, lager: Option<Lager> }

impl Ordner {
    fn kennt(&self, name: &str) -> bool { self.lager.as_ref().is_some_and(|l| l.teile.contains_key(name)) || self.eingebaut.iter().any(|(n, _)| *n == name) }

    /// Importierte Logos gehen den eingebauten vor.
    fn lesen(&self, name: &str) -> Option<Vec<u8>> {
        self.lager.as_ref().and_then(|l| l.lesen(name)).or_else(|| self.eingebaut.iter().find(|(n, _)| *n == name).map(|(_, b)| b.to_vec()))
    }
}

/// Je Logoordner, woher fehlende Logos kommen. Ein fremder Ordner (Entwicklung) steht nicht darin und bleibt, wie er ist.
static ORDNER: LazyLock<Mutex<HashMap<PathBuf, Ordner>>> = LazyLock::new(Mutex::default);

fn ausgepackt(ziel: &Path) -> Vec<String> {
    std::fs::read_dir(ziel).map(|r| r.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".svg")).collect()).unwrap_or_default()
}

/// Woran sich erkennen lässt, dass die ausgepackten Logos noch zu Programm und Paket passen.
fn stand(eingebaut: Eingebaut, paket: &Path) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for (name, bytes) in eingebaut { (name, bytes.len()).hash(&mut h); }
    let paket = std::fs::metadata(paket).ok()
        .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos())));
    format!("2 {:x} {paket:?}", h.finish())
}

/// Logoordner anmelden, beim Start und nach jedem Import. Es wird nichts ausgepackt; ausgepackte Logos, die sich
/// geändert haben, und ein übervoller Ordner (frühere Fassungen packten alles aus) werden geräumt. Dateien, die weder
/// zum Programm noch zum Paket gehören, bleiben. Gibt die Zahl der entfernten Dateien zurück.
pub fn anmelden(eingebaut: Eingebaut, paket: &Path, ziel: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(ziel)?;
    let mut alle = ORDNER.lock().unwrap_or_else(|e| e.into_inner());
    let o = Ordner { eingebaut, lager: Lager::oeffnen(paket) };
    // Neben dem Ordner, damit der Merker nicht als Logo zählt.
    let merker = ziel.with_file_name(format!("{}.stand", ziel.file_name().unwrap_or_default().to_string_lossy()));
    let jetzt = stand(eingebaut, paket);
    let da = ausgepackt(ziel);
    let voll = da.len() > HOECHSTENS_AUSGEPACKT;
    let mut n = 0;
    if voll || std::fs::read_to_string(&merker).ok().as_deref() != Some(&jetzt) {
        for name in da.iter().filter(|n| o.kennt(n)) {
            let datei = ziel.join(name);
            if (voll || std::fs::read(&datei).ok() != o.lesen(name)) && std::fs::remove_file(&datei).is_ok() { n += 1; }
        }
        let _ = std::fs::write(&merker, jetzt);
    }
    alle.insert(ziel.to_path_buf(), o);
    let _ = crate::doks::LOGO_HOLEN.set(logo_datei);
    Ok(n)
}

thread_local! {
    /// Läuft `mitschreiben`, stehen hier die Namen aller abgefragten Logos.
    static GEFRAGT: std::cell::RefCell<Option<BTreeSet<String>>> = const { std::cell::RefCell::new(None) };
}

/// Alle Logos, nach denen `f` in diesem Faden fragt, auch die fehlenden.
pub fn mitschreiben(f: impl FnOnce()) -> BTreeSet<String> {
    GEFRAGT.with(|g| *g.borrow_mut() = Some(BTreeSet::new()));
    f();
    GEFRAGT.with(|g| g.borrow_mut().take()).unwrap_or_default()
}

pub const BEDARF_DATEI: &str = "Cardfold Bedarfsliste.txt";

/// Bedarfsliste für ein kleines Logopaket: je Zeile die Kennung eines benutzten Kartendesigns oder ein Logoname.
/// `None`: Keine Karte braucht ein Logo.
pub fn bedarfsliste(designs: &BTreeSet<String>, logos: &BTreeSet<String>) -> Option<String> {
    let zeilen: Vec<&str> = designs.iter().filter(|d| d.starts_with("bank.")).chain(logos)
        .map(|z| z.trim()).filter(|z| !z.is_empty() && !z.contains(['\n', '\r'])).collect();
    (!zeilen.is_empty()).then(|| format!("cardfold-bedarf 1\n{}\n", zeilen.join("\n")))
}

/// Datei eines Logos (`name` ohne „.svg“); ein noch gepacktes wird dafür in den Logoordner geholt.
pub fn logo_datei(dir: &Path, name: &str) -> Option<PathBuf> {
    GEFRAGT.with(|g| if let Some(g) = g.borrow_mut().as_mut() { g.insert(name.to_string()); });
    let name = format!("{name}.svg");
    let ziel = dir.join(&name);
    if ziel.exists() { return Some(ziel); }
    let alle = ORDNER.lock().unwrap_or_else(|e| e.into_inner());
    let o = alle.get(dir)?;
    if !o.kennt(&name) { return None; }
    // Erst fertig schreiben, dann umbenennen: Ein anderer Faden sieht nie ein halbes Bild.
    let neu = dir.join(format!("{name}.neu"));
    std::fs::write(&neu, o.lesen(&name)?).and_then(|()| std::fs::rename(&neu, &ziel)).ok()?;
    Some(ziel)
}

/// Namen aller verfügbaren Logos (ohne „.svg“), gepackt oder nicht, alphabetisch.
pub fn logo_namen(dir: &Path) -> Vec<String> {
    let mut namen: BTreeSet<String> = ausgepackt(dir).into_iter().collect();
    if let Some(o) = ORDNER.lock().unwrap_or_else(|e| e.into_inner()).get(dir) {
        namen.extend(o.eingebaut.iter().map(|(n, _)| n.to_string()));
        namen.extend(o.lager.iter().flat_map(Lager::namen).map(String::from));
    }
    let mut v: Vec<String> = namen.into_iter().filter_map(|n| n.strip_suffix(".svg").map(String::from)).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paar(n: &str, t: &str) -> (String, String) { (n.into(), t.into()) }

    #[test]
    fn bedarfsliste_nennt_abgefragte_logos() {
        let dir = std::env::temp_dir().join("cardfold-gibt-es-nicht");
        logo_datei(&dir, "vorher");
        let logos = mitschreiben(|| { for n in ["visa", "muster bank", "visa"] { assert!(logo_datei(&dir, n).is_none()); } });
        logo_datei(&dir, "nachher");
        let designs = ["bank.muster.karte".to_string(), "eigenes-7".to_string()].into();
        assert_eq!(bedarfsliste(&designs, &logos).unwrap(), "cardfold-bedarf 1\nbank.muster.karte\nmuster bank\nvisa\n");
        assert!(bedarfsliste(&["eigenes-7".to_string()].into(), &mitschreiben(|| ())).is_none());
    }

    #[test]
    fn nur_verwendete_logos_liegen_ausgepackt_im_ordner() {
        let dir = std::env::temp_dir().join(format!("cardfold-logolager-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (paket, ziel) = (dir.join("logos.paket"), dir.join("logos"));
        std::fs::create_dir_all(&dir).unwrap();
        let lies = |n: &str| std::fs::read_to_string(logo_datei(&ziel, n).unwrap()).unwrap();
        static ALT: Eingebaut = &[("fest.svg", b"fest"), ("muster.svg", b"eingebaut")];
        static NEU: Eingebaut = &[("fest.svg", b"fest neu"), ("muster.svg", b"eingebaut")];

        assert!(logo_datei(&ziel, "fest").is_none(), "nicht angemeldet");
        anmelden(ALT, &paket, &ziel).unwrap();
        assert!(ausgepackt(&ziel).is_empty(), "nach dem Start liegt nichts ausgepackt da");
        assert_eq!((lies("muster").as_str(), ausgepackt(&ziel)), ("eingebaut", vec!["muster.svg".to_string()]));

        // Import: das gleichnamige Logo gewinnt, auch wenn es schon ausgepackt war; der Rest bleibt gepackt
        let viele: Vec<_> = (0..400).map(|i| paar(&format!("bank {i}.svg"), &format!("<svg>{i}</svg>").repeat(50))).chain([paar("muster.svg", "importiert")]).collect();
        std::fs::write(&paket, packen(None, "2027-01-01T10:00", "q", &viele, 1 << 20).unwrap().unwrap()).unwrap();
        assert_eq!(anmelden(ALT, &paket, &ziel).unwrap(), 1);
        assert_eq!((lies("muster").as_str(), lies("bank 7").as_str()), ("importiert", "<svg>7</svg>".repeat(50).as_str()));
        assert_eq!((ausgepackt(&ziel).len(), logo_namen(&ziel).len()), (2, 402));
        assert!(logo_datei(&ziel, "gibt es nicht").is_none());

        // ergänzen, ohne die vorhandenen neu zu packen
        let l = Lager::oeffnen(&paket).unwrap();
        let mehr = packen(Some(&l), "2027-01-02T10:00", "q", &[paar("neue bank.svg", "neu"), paar("bank 7.svg", "sieben")], 1 << 20).unwrap().unwrap();
        assert!(packen(Some(&l), "x", "q", &[], 100).unwrap().is_none(), "zu groß");
        std::fs::write(&paket, &mehr).unwrap();
        assert_eq!(anmelden(ALT, &paket, &ziel).unwrap(), 1, "nur das geänderte");
        assert_eq!((lies("bank 7").as_str(), lies("neue bank").as_str(), lies("bank 8").len()), ("sieben", "neu", 600));
        assert_eq!(Lager::oeffnen(&paket).unwrap().alle().unwrap().len(), 402);

        // neue Programmfassung: geändertes eingebautes Logo wird beim nächsten Gebrauch frisch geholt
        assert_eq!(lies("fest"), "fest");
        assert_eq!(anmelden(NEU, &paket, &ziel).unwrap(), 1);
        assert_eq!(lies("fest"), "fest neu");
        assert_eq!(anmelden(NEU, &paket, &ziel).unwrap(), 0);

        // frühere Fassungen packten alles aus: wird einmal geräumt, Fremdes bleibt
        for (n, t) in &viele { std::fs::write(ziel.join(n), t).unwrap(); }
        std::fs::write(ziel.join("eigenes.svg"), "x").unwrap();
        assert!(anmelden(NEU, &paket, &ziel).unwrap() > 400);
        assert_eq!(ausgepackt(&ziel), vec!["eigenes.svg".to_string()]);

        // beschädigte Dateien: kein Absturz
        for ende in [10, 60, mehr.len() - 5] { std::fs::write(&paket, &mehr[..ende]).unwrap(); assert!(Lager::oeffnen(&paket).is_none(), "{ende}"); }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
