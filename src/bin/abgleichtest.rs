//! Probe für den Abgleich: zwei Geräte im selben Prozess über 127.0.0.1.
//! Aufruf: abgleichtest <ordner> (Testtresor.kdbx wird dorthin kopiert), Passwort in CARDFOLD_PW.
#[path = "../i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../design.rs"] #[allow(dead_code)] mod design;
#[path = "../templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../types.rs"] #[allow(dead_code)] mod types;
#[path = "../vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../sync.rs"] #[allow(dead_code)] mod sync;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use sync::{Engine, Event};
use vault::Vault;

const LO: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn wait(rx: &mpsc::Receiver<(char, Event)>, what: &str) -> Vec<(char, Event)> {
    let mut got = vec![];
    while let Ok(x) = rx.recv_timeout(Duration::from_secs(10)) {
        let stop = matches!(&x.1, Event::Done { .. } | Event::Joined { .. } | Event::PairedHost { .. } | Event::PairFailed(_));
        println!("  [{}] {}", x.0, short(&x.1));
        got.push(x);
        if stop && what != "beide" { break; }
        if what == "beide" && got.iter().filter(|g| matches!(g.1, Event::Done { .. })).count() == 2 { break; }
    }
    got
}

fn short(e: &Event) -> String {
    match e {
        Event::Received { from_name, bytes, .. } => format!("empfangen von {from_name}: {} Byte", bytes.len()),
        Event::Done { from_name, exchanged, .. } => format!("fertig mit {from_name}, ausgetauscht: {exchanged}"),
        Event::PairedHost { member, .. } => format!("gekoppelt: {}", member.name),
        Event::Joined { vault_name, host_name, .. } => format!("beigetreten: {vault_name} von {host_name}"),
        Event::PairFailed(s) => format!("Kopplung fehlgeschlagen: {s}"),
        Event::Found { label, addr } => format!("gefunden {label} {addr}"),
        Event::Error(s) => format!("Fehler: {s}"),
        other => format!("{other:?}").chars().take(200).collect(),
    }
}

fn main() {
    let dir = Path::new(&std::env::args().nth(1).expect("Ordner")).to_path_buf();
    let pw = std::env::var("CARDFOLD_PW").expect("CARDFOLD_PW");
    let pw_b = "Gerät-B Test 456!";
    std::fs::create_dir_all(&dir).unwrap();
    let (pa, pb) = (dir.join("Laptop.kdbx"), dir.join("Handy.kdbx"));
    let _ = std::fs::remove_file(&pb);
    std::fs::copy("testdaten/Testtresor.kdbx", &pa).unwrap();

    let (tx, rx) = mpsc::channel::<(char, Event)>();
    let (ta, tb) = (tx.clone(), tx.clone());
    let ea = Engine::start(LO, 0, 0, move |e| { let _ = ta.send(('A', e)); }).unwrap();
    let eb = Engine::start(LO, 0, 0, move |e| { let _ = tb.send(('B', e)); }).unwrap();
    let addr_a = SocketAddr::new(LO, ea.port());

    let mut a = Vault::open(&pa, &pw).unwrap();
    a.sync_setup("Laptop", "install-A").unwrap();
    ea.set_vault(a.sync_snapshot("install-A").unwrap());

    println!("1. Falscher Code");
    ea.offer_pairing(&a.sync_group().unwrap().sync_id, "1234 5678");
    eb.join(vec![addr_a], "1234 5679", "Handy", "install-B");
    wait(&rx, "");

    println!("2. Richtiger Code");
    let code = sync::new_pair_code();
    ea.offer_pairing(&a.sync_group().unwrap().sync_id, &code);
    eb.join(vec![addr_a], &code, "Handy", "install-B");
    let mut b: Option<Vault> = None;
    for (who, e) in wait(&rx, "").into_iter().chain(wait(&rx, "")) {
        match e {
            Event::PairedHost { member, .. } if who == 'A' => {
                let mut m = a.sync_members(); m.push(member); a.set_sync_members(&m); a.save().unwrap();
                ea.set_vault(a.sync_snapshot("install-A").unwrap());
            }
            Event::Joined { group, members, me, bytes, pw, .. } => {
                let mut v = Vault::adopt(&pb, &bytes, &pw, pw_b).unwrap();
                v.sync_store_joined(&me, &group, &members).unwrap();
                eb.set_vault(v.sync_snapshot("install-B").unwrap());
                b = Some(v);
            }
            _ => {}
        }
    }
    let mut b = b.expect("Handy hat keinen Tresor");
    println!("   Geräte A: {:?}", a.sync_members().iter().map(|m| m.name.clone()).collect::<Vec<_>>());
    println!("   Geräte B: {:?}", b.sync_members().iter().map(|m| m.name.clone()).collect::<Vec<_>>());
    println!("   gleicher Stand: {}", a.fingerprint() == b.fingerprint());
    drop(b);
    let mut b = Vault::open(&pb, pw_b).expect("Handy-Tresor mit eigenem Passwort");
    println!("   Handy-Tresor mit eigenem Passwort geöffnet, {} Einträge", b.entries().0.len());

    println!("3. Änderungen auf beiden Seiten, dann Abgleich");
    std::thread::sleep(Duration::from_millis(1100));
    let (live, _) = a.entries();
    let mut amex = live.iter().find(|e| e.title == "American Express").unwrap().clone();
    amex.set("Notes", "auf dem Laptop geändert");
    a.upsert(&amex).unwrap();
    let mut neu = b.new_entry("login");
    neu.title = "Neu auf dem Handy".into();
    neu.set("UserName", "erika@example.org");
    b.upsert(&neu).unwrap();
    let jcb = b.entries().0.into_iter().find(|e| e.title == "JCB").unwrap();
    b.move_to_trash(&jcb.uuid).unwrap();
    ea.set_vault(a.sync_snapshot("install-A").unwrap());
    eb.set_vault(b.sync_snapshot("install-B").unwrap());
    eb.sync_with(&b.sync_group().unwrap().sync_id, addr_a);
    for (who, e) in wait(&rx, "beide") {
        if let Event::Received { bytes, pw, .. } = e {
            let v = if who == 'A' { &mut a } else { &mut b };
            println!("  [{who}] eingearbeitet: {} Änderungen", v.merge_transfer(&bytes, &pw).unwrap());
        }
    }
    let show = |v: &mut Vault| {
        let (live, bin) = v.entries();
        format!("{} Einträge, Papierkorb {:?}, neu: {}, Amex-Notiz: {:?}", live.len(), bin.iter().map(|e| e.title.clone()).collect::<Vec<_>>(),
                live.iter().any(|e| e.title == "Neu auf dem Handy"), live.iter().find(|e| e.title == "American Express").and_then(|e| e.get("Notes").map(String::from)))
    };
    println!("   A: {}", show(&mut a));
    println!("   B: {}", show(&mut b));
    println!("   gleicher Stand: {}", a.fingerprint() == b.fingerprint());

    let (la, lb) = (a.fingerprint_lines(), b.fingerprint_lines());
    for l in la.iter().filter(|l| !lb.contains(l)) { println!("   nur A: {}", &l[..l.len().min(150)]); }
    for l in lb.iter().filter(|l| !la.contains(l)) { println!("   nur B: {}", &l[..l.len().min(150)]); }
    println!("4. Erneuter Abgleich ohne Änderung");
    ea.set_vault(a.sync_snapshot("install-A").unwrap());
    eb.set_vault(b.sync_snapshot("install-B").unwrap());
    eb.sync_with(&b.sync_group().unwrap().sync_id, addr_a);
    wait(&rx, "beide");

    println!("5. Fremdes Gerät mit eigenem Schlüssel");
    let ec = Engine::start(LO, 0, 0, |e| println!("  [C] {}", short(&e))).unwrap();
    let pc = dir.join("Fremd.kdbx");
    std::fs::copy(&pb, &pc).unwrap();
    let mut c = Vault::open(&pc, pw_b).unwrap();
    c.sync_setup("Fremd", "install-C").unwrap();
    ec.set_vault(c.sync_snapshot("install-C").unwrap());
    ec.sync_with(&c.sync_group().unwrap().sync_id, addr_a);
    std::thread::sleep(Duration::from_secs(2));
    while let Ok(x) = rx.try_recv() { println!("  [{}] {}", x.0, short(&x.1)); }

    println!("6. Handy entfernen, dann mit demselben Schlüssel neu koppeln");
    let hid = b.sync_identity("install-B").unwrap().device_id;
    let mut m = a.sync_members();
    for x in m.iter_mut().filter(|x| x.id == hid) { x.removed = Some(chrono::Utc::now().timestamp()); }
    a.set_sync_members(&m); a.save().unwrap();
    ea.set_vault(a.sync_snapshot("install-A").unwrap());
    eb.sync_with(&b.sync_group().unwrap().sync_id, addr_a);
    std::thread::sleep(Duration::from_secs(2));
    while let Ok(x) = rx.try_recv() { println!("  [{}] {}", x.0, short(&x.1)); }
    std::thread::sleep(Duration::from_millis(1100));
    let code = sync::new_pair_code();
    ea.offer_pairing(&a.sync_group().unwrap().sync_id, &code);
    eb.join_as(vec![addr_a], &code, b.sync_identity("install-B").unwrap());
    for (who, e) in wait(&rx, "").into_iter().chain(wait(&rx, "")) {
        match e {
            Event::PairedHost { member, .. } if who == 'A' => {
                let mut m = a.sync_members(); m.retain(|x| x.id != member.id); m.push(member); a.set_sync_members(&m); a.save().unwrap();
                ea.set_vault(a.sync_snapshot("install-A").unwrap());
            }
            Event::Joined { group, members, me, bytes, pw, .. } => {
                b.merge_transfer(&bytes, &pw).unwrap();
                b.sync_store_joined(&me, &group, &members).unwrap();
                println!("   gleiche Kennung wie vorher: {}", me.device_id == hid);
                eb.set_vault(b.sync_snapshot("install-B").unwrap());
            }
            _ => {}
        }
    }
    let act = |v: &Vault| v.sync_members().iter().filter(|m| m.active()).map(|m| m.name.clone()).collect::<Vec<_>>();
    println!("   aktiv A: {:?}, B: {:?}, Einträge in der Liste A: {}", act(&a), act(&b), a.sync_members().len());
    eb.sync_with(&b.sync_group().unwrap().sync_id, addr_a);
    for (who, e) in wait(&rx, "beide") {
        if let Event::Received { bytes, pw, .. } = e { let v = if who == 'A' { &mut a } else { &mut b }; v.merge_transfer(&bytes, &pw).unwrap(); }
    }
    println!("   nach Abgleich aktiv A: {:?}, B: {:?}, gleicher Stand: {}", act(&a), act(&b), a.fingerprint() == b.fingerprint());
}
