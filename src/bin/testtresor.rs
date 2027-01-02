//! Legt den Android-Testtresor an: Kopie von testdaten/Testtresor.kdbx plus zwei Anmeldungen
//! für den Autofill-Test (eine passt zum Testformular, eine nicht) und eine für die lokale Testanmeldeseite
//! des Browser-Tests am PC (http://127.0.0.1:8765). Nur erfundene Testwerte.
//! Aufruf: testtresor <quelle.kdbx|neu> <ziel.kdbx> [<Verknüpfung.json>], Passwort in CARDFOLD_PW. Mit dritter Angabe
//! gilt ein Testbrowser als verbunden; die Datei passt zu src/bin/browsertest.rs.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, dst) = (std::path::Path::new(&a[1]), std::path::Path::new(&a[2]));
    let pw = std::env::var("CARDFOLD_PW").expect("CARDFOLD_PW fehlt");
    let mut v = if a[1] == "neu" { vault::Vault::create(dst, &pw, "Testtresor").expect("Anlegen") } else {
        std::fs::copy(src, dst).expect("Kopieren");
        vault::Vault::open(dst, &pw).expect("Öffnen")
    };
    if let Some(datei) = a.get(3) {
        let (id, key) = ("Testbrowser", "Q2FyZGZvbGQtVGVzdGJyb3dzZXItU2NobHVlc3NlbCE=");
        v.set_meta_text(&format!("KPXC_BROWSER_{id}"), Some(key.into()));
        std::fs::write(datei, format!("{{\"id\":\"{id}\",\"key\":\"{key}\"}}")).expect("Verknüpfung");
    }
    let (live, _) = v.entries();
    for (title, user, pass, url) in [
        ("Testformular", "erika.musterfrau@example.org", "Formular-Test-7!", "androidapp://de.physikalis.cardfold.testform"),
        ("Beispiel-Shop", "erika@example.org", "Shop-Test-3?", "https://shop.example.org"),
        ("Lokale Testanmeldung", "K-4711", "Anmelde-Test-5!", "http://127.0.0.1:8765/login.html"),
    ] {
        if live.iter().any(|e| e.title == title) { continue; }
        let mut e = v.new_entry("login");
        e.title = title.into();
        e.set("UserName", user);
        e.set("Password", pass);
        e.set("URL", url);
        v.upsert(&e).expect("Eintrag");
    }
    v.save().expect("Speichern");
    let (live, _) = v.entries();
    println!("{} Einträge: {}", live.len(), live.iter().map(|e| e.title.as_str()).collect::<Vec<_>>().join(", "));
}
