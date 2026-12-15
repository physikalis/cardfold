//! Strichcodes für Kunden- und Allzweckkarten: Code 128 und EAN-13 als SVG (ohne fremde Bibliothek).
//! QR-Codes zeichnet doks.rs mit der Bibliothek `qrcode`.

use std::fmt::Write;

/// Code-128-Muster (Breiten von Strich, Lücke, Strich …) für die Werte 0–106 (106 = Stopp).
const C128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213",
    "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132",
    "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211",
    "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313",
    "231113", "231311", "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331",
    "231131", "213113", "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111",
    "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214",
    "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111",
    "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141",
    "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

fn push_widths(out: &mut Vec<bool>, widths: &str) {
    for (i, c) in widths.chars().enumerate() {
        let n = c.to_digit(10).unwrap_or(1);
        for _ in 0..n { out.push(i % 2 == 0); }
    }
}

/// Code 128 (Zeichensatz B, reine Ziffernfolgen gerader Länge in Zeichensatz C). `None` bei Zeichen außerhalb ASCII 32–126.
pub fn code128(data: &str) -> Option<Vec<bool>> {
    if data.is_empty() { return None; }
    let digits = data.len() >= 4 && data.len() % 2 == 0 && data.bytes().all(|b| b.is_ascii_digit());
    let mut vals: Vec<usize> = vec![];
    if digits {
        vals.push(105);
        for ch in data.as_bytes().chunks(2) { vals.push(((ch[0] - b'0') * 10 + (ch[1] - b'0')) as usize); }
    } else {
        vals.push(104);
        for b in data.bytes() {
            if !(32..=126).contains(&b) { return None; }
            vals.push((b - 32) as usize);
        }
    }
    let sum = vals.iter().enumerate().map(|(i, v)| if i == 0 { *v } else { v * i }).sum::<usize>() % 103;
    vals.push(sum);
    vals.push(106);
    let mut out = vec![];
    for v in vals { push_widths(&mut out, C128[v]); }
    Some(out)
}

const EAN_L: [&str; 10] = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
const EAN_PARITY: [&str; 10] = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];

/// Prüfziffer einer EAN-13 aus den ersten zwölf Ziffern.
pub fn ean13_check(d12: &[u8]) -> u8 {
    let s: u32 = d12.iter().enumerate().map(|(i, d)| *d as u32 * if i % 2 == 0 { 1 } else { 3 }).sum();
    ((10 - s % 10) % 10) as u8
}

/// EAN-13 aus 12 Ziffern (Prüfziffer wird ergänzt) oder 13 Ziffern (Prüfziffer muss stimmen).
pub fn ean13(data: &str) -> Option<(Vec<bool>, String)> {
    let d: Vec<u8> = data.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_digit(10).map(|x| x as u8)).collect::<Option<_>>()?;
    let full: Vec<u8> = match d.len() {
        12 => { let mut v = d.clone(); v.push(ean13_check(&d)); v }
        13 if ean13_check(&d[..12]) == d[12] => d,
        _ => return None,
    };
    let bits = |s: &str| s.chars().map(|c| c == '1').collect::<Vec<bool>>();
    let mut out = bits("101");
    let parity = EAN_PARITY[full[0] as usize];
    for (i, p) in parity.chars().enumerate() {
        let l = bits(EAN_L[full[1 + i] as usize]);
        if p == 'L' { out.extend(l); } else { out.extend(l.iter().rev().map(|b| !b)); }
    }
    out.extend(bits("01010"));
    for i in 0..6 { out.extend(bits(EAN_L[full[7 + i] as usize]).iter().map(|b| !b)); }
    out.extend(bits("101"));
    Some((out, full.iter().map(|d| (b'0' + d) as char).collect()))
}

/// Strichcode als SVG-Gruppe in einem Rechteck (weißer Grund, Klartext darunter). `None`, wenn das Format
/// nicht gezeichnet werden kann oder die Daten nicht passen.
pub fn svg(x: f64, y: f64, w: f64, h: f64, format: &str, data: &str) -> Option<String> {
    let data = data.trim();
    let (mods, text) = match format {
        "code128" => (code128(data)?, data.to_string()),
        "ean13" => ean13(data)?,
        _ => return None,
    };
    let quiet = 10.0;
    let total = mods.len() as f64 + 2.0 * quiet;
    let text_h = (h * 0.22).clamp(2.0, 3.4);
    let bar_h = h - text_h - 1.6;
    let m = (w - 2.0) / total;
    let mut s = String::new();
    let _ = write!(s, "<g><rect x=\"{x:.3}\" y=\"{y:.3}\" width=\"{w:.3}\" height=\"{h:.3}\" rx=\"1\" fill=\"#ffffff\"/>");
    let mut p = String::new();
    let mut i = 0;
    while i < mods.len() {
        if mods[i] {
            let start = i;
            while i < mods.len() && mods[i] { i += 1; }
            let bx = x + 1.0 + (quiet + start as f64) * m;
            let _ = write!(p, "M{bx:.3} {:.3}h{:.3}v{bar_h:.3}h-{:.3}z", y + 0.8, (i - start) as f64 * m, (i - start) as f64 * m);
        } else { i += 1; }
    }
    let _ = write!(s, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    let tx = x + w / 2.0;
    let ty = y + h - 0.7;
    let esc = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let _ = write!(s, "<text x=\"{tx:.3}\" y=\"{ty:.3}\" font-size=\"{text_h:.2}\" font-family=\"DejaVu Sans Mono\" text-anchor=\"middle\" fill=\"#111111\" letter-spacing=\"0.3\">{esc}</text></g>");
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code128_tabelle() {
        for (i, p) in C128.iter().enumerate() {
            let sum: u32 = p.chars().map(|c| c.to_digit(10).unwrap()).sum();
            assert_eq!(sum, if i == 106 { 13 } else { 11 }, "Muster {i}");
        }
        let mut u: Vec<&str> = C128.to_vec();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), 107);
        // Beispiel „PJJ123C“ in Zeichensatz B: 104+48+84+126+68+90+114+245 = 879, 879 mod 103 = 55.
        let m = code128("PJJ123C").unwrap();
        assert_eq!(m.len(), 11 * (1 + 7 + 1) + 13);
        let vals: Vec<usize> = std::iter::once(104).chain("PJJ123C".bytes().map(|b| (b - 32) as usize)).collect();
        let sum = vals.iter().enumerate().map(|(i, v)| if i == 0 { *v } else { v * i }).sum::<usize>() % 103;
        assert_eq!(sum, 55);
        assert!(code128("Ä").is_none());
        // Ziffern in Zeichensatz C: halb so viele Zeichen.
        assert_eq!(code128("12345678").unwrap().len(), 11 * (1 + 4 + 1) + 13);
    }

    #[test]
    fn ean13_beispiel() {
        assert_eq!(ean13_check(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3]), 1);
        let (m, t) = ean13("400638133393").unwrap();
        assert_eq!(t, "4006381333931");
        assert_eq!(m.len(), 95);
        assert!(ean13("4006381333932").is_none());
        assert!(svg(0.0, 0.0, 40.0, 12.0, "ean13", "4006381333931").is_some());
        assert!(svg(0.0, 0.0, 40.0, 12.0, "pdf417", "x").is_none());
    }
}
