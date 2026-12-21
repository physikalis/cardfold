//! Zeitangaben zu Passwörtern aus der KDBX-Datei (Kindmodul von `vault`, liest die Einträge direkt):
//! wann ein Passwortfeld zuletzt geändert wurde (aus dem Verlauf des Eintrags) und das KeePass-Ablaufdatum.
//! Für die Sicherheitsübersicht; Passwörter verlassen dieses Modul nicht.

use super::*;

/// Zeitangaben eines Eintrags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PwZeiten {
    /// Feldschlüssel → Zeitpunkt, seit dem der heutige Wert gilt (UTC).
    pub geaendert: HashMap<String, NaiveDateTime>,
    /// KeePass-Ablaufdatum („Läuft ab“), falls gesetzt (UTC).
    pub ablauf: Option<NaiveDateTime>,
}

impl Vault {
    /// Für alle Einträge (Kennung wie `Entry::uuid`): seit wann gilt der Wert der genannten Felder, und wann läuft er ab?
    /// Ein Wert gilt seit dem ältesten Stand am Ende des Verlaufs, der ihn schon hatte; ohne Verlauf seit der Anlage.
    pub fn pw_zeiten(&self, felder: &[&str]) -> HashMap<String, PwZeiten> {
        let mut out = HashMap::new();
        for e in self.db.iter_all_entries() {
            let mut z = PwZeiten { ablauf: if e.times.expires == Some(true) { Some(e.times.expiry) } else { None }, ..Default::default() };
            let mut staende: Vec<&keepass::db::Entry> = e.history.as_ref().map(|h| h.get_entries().iter().collect()).unwrap_or_default();
            staende.sort_by_key(|h| h.times.last_modification);
            let angelegt = e.times.creation.or(e.times.last_modification).unwrap_or_default();
            for f in felder {
                let wert = |x: &keepass::db::Entry| -> String { x.fields.get(*f).map(|v| { let s: &str = v.get(); s.to_string() }).unwrap_or_default() };
                let jetzt = wert(&e);
                if jetzt.is_empty() { continue; }
                // Vom neuesten Stand rückwärts, solange der Wert gleich bleibt.
                let mut seit = e.times.last_modification.unwrap_or(angelegt);
                let mut alle_gleich = true;
                for h in staende.iter().rev() {
                    if wert(h) != jetzt { alle_gleich = false; break; }
                    if let Some(t) = h.times.last_modification { seit = t; }
                }
                if alle_gleich { seit = seit.min(angelegt); }
                z.geaendert.insert(f.to_string(), seit);
            }
            out.insert(uuid_b64(e.id()), z);
        }
        out
    }

    /// Nur für Tests: Ablaufdatum setzen bzw. Zeitpunkte zurückdatieren (Anlage und Änderung, Verlauf leeren).
    #[cfg(test)]
    pub fn test_zeiten(&mut self, uuid: &str, ablauf: Option<NaiveDateTime>, geaendert: Option<NaiveDateTime>) {
        let Some(id) = self.find(uuid) else { return };
        let mut e = self.db.entry_mut(id).unwrap();
        if let Some(a) = ablauf { e.times.expires = Some(true); e.times.expiry = a; }
        if let Some(t) = geaendert { e.times.creation = Some(t); e.times.last_modification = Some(t); e.history = None; }
    }
}
