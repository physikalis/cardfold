//! Probe für Ordner (KDBX-Gruppen): anlegen, verschieben, auflösen, wieder öffnen, Zusammenführen.
//! Aufruf: ordnertest <ordner>
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;
use vault::Vault;

fn check(ok: bool, what: &str) { println!("{} {what}", if ok { "OK  " } else { "FEHLER" }); if !ok { std::process::exit(1); } }

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("Ordner"));
    std::fs::create_dir_all(&dir).unwrap();
    let pa = dir.join("A.kdbx");
    let _ = std::fs::remove_file(&pa);
    let pw = "test1234";
    let mut a = Vault::create(&pa, pw, "Ordnerprobe").unwrap();
    let mut e1 = a.new_entry("credit_card"); e1.title = "BCP Débito".into(); e1.set("Card Number", "4111111111111111");
    let mut e2 = a.new_entry("credit_card"); e2.title = "JCB".into();
    let mut e3 = a.new_entry("login"); e3.title = "Mail".into();
    let bank = a.create_folder("Bankkarten", "", "sym:account_balance_outlined", None).unwrap();
    let png = std::fs::read(std::env::args().nth(2).unwrap_or_default()).ok();
    let bcp = a.create_folder("BCP", &bank, "img", png.clone()).unwrap();
    e1.folder = bcp.clone();
    for e in [&e1, &e2, &e3] { a.upsert(e).unwrap(); }
    let f = a.folders();
    check(f.len() == 2 && f[0].name == "Bankkarten" && f[1].parent == bank, "zwei Ordner, BCP in Bankkarten");
    let (live, _) = a.entries();
    check(live.iter().find(|e| e.title == "BCP Débito").unwrap().folder == bcp, "neue Karte liegt in BCP");
    a.move_entry(&live.iter().find(|e| e.title == "JCB").unwrap().uuid, &bank).unwrap();
    // Kopie als zweites Gerät
    let pb = dir.join("B.kdbx");
    std::fs::copy(&pa, &pb).unwrap();
    drop(a);
    let mut a = Vault::open(&pa, pw).unwrap();
    let (live, _) = a.entries();
    check(live.iter().find(|e| e.title == "JCB").unwrap().folder == bank, "JCB nach Wiederöffnen in Bankkarten");
    check(a.folders()[1].icon == "img" && (png.is_none() || a.folders()[1].icon_png.is_some()), "Ordnerbild gespeichert");
    std::thread::sleep(std::time::Duration::from_millis(1100)); // KDBX-Zeitstempel sind sekundengenau
    // Änderungen auf A: Mail in neuen Ordner, BCP umbenennen; B führt zusammen
    let privat = a.create_folder("Privat", "", "", None).unwrap();
    let mail = live.iter().find(|e| e.title == "Mail").unwrap().uuid.clone();
    a.move_entry(&mail, &privat).unwrap();
    a.update_folder(&bcp, "BCP Perú", &bank, "bank:bcp", None).unwrap();
    let (bytes, key) = a.transfer().unwrap();
    let mut b = Vault::open(&pb, pw).unwrap();
    let n = b.merge_transfer(&bytes, &key).unwrap();
    let (bl, _) = b.entries();
    let bf = b.folders();
    println!("     B nach Zusammenführen: {n} Änderungen, Ordner {:?}", bf.iter().map(|f| (&f.name, &f.icon)).collect::<Vec<_>>());
    check(bf.iter().any(|f| f.name == "Privat"), "neuer Ordner kommt auf B an");
    check(bl.iter().find(|e| e.title == "Mail").unwrap().folder == privat, "Verschiebung kommt auf B an");
    check(bf.iter().any(|f| f.name == "BCP Perú" && f.icon == "bank:bcp"), "Umbenennung und Symbol kommen auf B an");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    // Auflösen
    a.delete_folder(&bank).unwrap();
    let (live, _) = a.entries();
    check(live.iter().find(|e| e.title == "JCB").unwrap().folder.is_empty(), "nach Auflösen liegt JCB oben");
    check(a.folders().iter().any(|f| f.name == "BCP Perú" && f.parent.is_empty()), "Unterordner rutscht nach oben");
    let (bytes, key) = a.transfer().unwrap();
    b.merge_transfer(&bytes, &key).unwrap();
    check(!b.folders().iter().any(|f| f.name == "Bankkarten"), "Auflösen kommt auf B an");
    println!("fertig: {}", pa.display());
}
