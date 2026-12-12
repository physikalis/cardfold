//! Passwortgenerator und Stärkeschätzung – dieselbe Logik wie in src/settings.rs der PC-App
//! (dort hängt sie an den PC-Einstellungen, deshalb hier als Kopie).

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!#$%&*+-=?@^_.,:;~()[]{}";
const AMBIGUOUS: &str = "Il1O0o|`'\"";

fn rand_below(n: usize) -> usize {
    // Zufall aus dem Betriebssystem, ohne Verzerrung (Verwerfungsmethode).
    let n = n as u64;
    let limit = u64::MAX - (u64::MAX % n);
    loop {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("Zufallsquelle");
        let v = u64::from_le_bytes(b);
        if v < limit { return (v % n) as usize; }
    }
}

pub fn generate(length: usize, lower: bool, upper: bool, digits: bool, symbols: bool, avoid_ambiguous: bool) -> Option<String> {
    let filt = |s: &str| -> Vec<char> { s.chars().filter(|c| !avoid_ambiguous || !AMBIGUOUS.contains(*c)).collect() };
    let classes: Vec<Vec<char>> = [(lower, LOWER), (upper, UPPER), (digits, DIGITS), (symbols, SYMBOLS)].iter()
        .filter(|(on, _)| *on).map(|(_, s)| filt(s)).filter(|c| !c.is_empty()).collect();
    if classes.is_empty() || length < classes.len() { return None; }
    let all: Vec<char> = classes.concat();
    let mut chars: Vec<char> = classes.iter().map(|c| c[rand_below(c.len())]).collect();
    while chars.len() < length { chars.push(all[rand_below(all.len())]); }
    for i in (1..chars.len()).rev() { let j = rand_below(i + 1); chars.swap(i, j); }
    Some(chars.into_iter().collect())
}

const COMMON: [&str; 19] = ["password", "passwort", "contraseña", "123456", "12345678", "123456789", "1234567890", "qwerty", "qwertz", "abc123",
    "letmein", "iloveyou", "admin", "welcome", "hallo123", "passwort1", "password1", "111111", "000000"];

pub fn entropy_bits(pw: &str) -> f64 {
    if pw.is_empty() || COMMON.contains(&pw.to_lowercase().as_str()) { return 0.0; }
    let mut pool = 0.0;
    if pw.chars().any(|c| c.is_ascii_lowercase()) { pool += 26.0; }
    if pw.chars().any(|c| c.is_ascii_uppercase()) { pool += 26.0; }
    if pw.chars().any(|c| c.is_ascii_digit()) { pool += 10.0; }
    if pw.chars().any(|c| !c.is_ascii_alphanumeric()) { pool += 33.0; }
    let r: Vec<i64> = pw.chars().map(|c| c as i64).collect();
    let mut eff = 1.0;
    for i in 1..r.len() { eff += if (r[i] - r[i - 1]).abs() <= 1 { 0.5 } else { 1.0 }; }
    let distinct = r.iter().collect::<std::collections::HashSet<_>>().len().max(2) as f64;
    let bits = eff * (pool as f64).log2();
    let cap = r.len() as f64 * (distinct * 2.0).log2();
    bits.min(cap)
}

/// 0 sehr schwach … 4 sehr stark
pub fn strength(pw: &str) -> usize {
    let b = entropy_bits(pw);
    if b < 28.0 { 0 } else if b < 40.0 { 1 } else if b < 60.0 { 2 } else if b < 80.0 { 3 } else { 4 }
}
