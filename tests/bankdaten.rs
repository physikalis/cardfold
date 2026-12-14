//! Führt die Tests aus `src/bankdaten.rs` aus, solange das Modul noch nicht in `main.rs`
//! eingehängt ist:  cargo test --test bankdaten

#[path = "../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../src/bankdaten.rs"] #[allow(dead_code)] mod bankdaten;
