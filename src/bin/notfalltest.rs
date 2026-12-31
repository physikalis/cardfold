//! Probe Schlüsseldatei: anlegen, setzen, mit/ohne öffnen; Datei für keepassxc-cli ablegen.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;
#[path = "../notfall.rs"] mod notfall;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut v = vault::Vault::open(std::path::Path::new(&a[1]), &a[2]).unwrap();
    let (live, _) = v.entries();
    let html = notfall::sheet_html(&v, &live, 0, &v.path.display().to_string(), "C:\\Users\\…\\AppData\\Roaming\\Cardfold\\Sicherungen\\Testtresor", None);
    std::fs::write(&a[3], html).unwrap();
    println!("ok");
}
