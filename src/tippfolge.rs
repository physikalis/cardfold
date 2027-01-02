//! Auto-Type: Tippfolgen und Fenstertitel-Muster wie in KeePass, für alle Betriebssysteme gleich.

/// Ein Schritt der Tippfolge.
#[derive(Clone, Debug, PartialEq)]
pub enum Act { Text(String), Key(u16), Delay(u64) }

/// Werte wie unter Windows (virtuelle Tastencodes)
pub const VK_TAB_: u16 = 0x09;
pub const VK_ENTER_: u16 = 0x0d;
pub const VK_SPACE_: u16 = 0x20;

/// Tippfolge aus einer KeePass-Sequenz wie „{USERNAME}{TAB}{PASSWORD}{ENTER}“.
pub fn parse(seq: &str, field: impl Fn(&str) -> String) -> Vec<Act> {
    let mut out: Vec<Act> = vec![];
    let push_text = |out: &mut Vec<Act>, s: &str| {
        if s.is_empty() { return; }
        if let Some(Act::Text(t)) = out.last_mut() { t.push_str(s); } else { out.push(Act::Text(s.to_string())); }
    };
    let mut rest = seq;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix('{') {
            // {{} und {}} sind wörtliche Klammern
            if let Some(r) = stripped.strip_prefix("{}") { push_text(&mut out, "{"); rest = r; continue; }
            if let Some(r) = stripped.strip_prefix("}}") { push_text(&mut out, "}"); rest = r; continue; }
            let Some(end) = stripped.find('}') else { push_text(&mut out, rest); break };
            let tok = &stripped[..end];
            rest = &stripped[end + 1..];
            let up = tok.to_uppercase();
            let (name, arg) = match up.split_once([' ', '=']) { Some((a, b)) => (a.to_string(), b.trim().to_string()), None => (up.clone(), String::new()) };
            let times = arg.parse::<usize>().unwrap_or(1).clamp(1, 50);
            match name.as_str() {
                "TAB" => for _ in 0..times { out.push(Act::Key(VK_TAB_)) },
                "ENTER" => for _ in 0..times { out.push(Act::Key(VK_ENTER_)) },
                "SPACE" => for _ in 0..times { out.push(Act::Key(VK_SPACE_)) },
                "DELAY" => out.push(Act::Delay(arg.parse().unwrap_or(0))),
                "USERNAME" => push_text(&mut out, &field("UserName")),
                "PASSWORD" => push_text(&mut out, &field("Password")),
                "URL" => push_text(&mut out, &field("URL")),
                "TITLE" => push_text(&mut out, &field("Title")),
                "NOTES" => push_text(&mut out, &field("Notes")),
                // Zwei-Faktor-Code: {TOTP} (KeePassXC) bzw. {TIMEOTP} (KeePass 2)
                "TOTP" | "TIMEOTP" => push_text(&mut out, &field(crate::totp::CODE_FIELD)),
                _ if up.starts_with("S:") => push_text(&mut out, &field(&tok[2..])),
                // Feldverweis direkt in der Sequenz: als ganzer Platzhalter an den Aufrufer
                _ if up.starts_with("REF:") => push_text(&mut out, &field(&format!("{{{tok}}}"))),
                _ => {} // Unbekanntes überspringen statt Unsinn zu tippen
            }
        } else if let Some(r) = rest.strip_prefix('~') {
            out.push(Act::Key(VK_ENTER_)); rest = r;
        } else {
            let n = rest.find(['{', '~']).unwrap_or(rest.len());
            push_text(&mut out, &rest[..n]);
            rest = &rest[n..];
        }
    }
    out
}

/// Fenstertitel passt zu einem Muster mit * als Platzhalter (ohne Groß-/Kleinschreibung).
pub fn wildcard(pattern: &str, title: &str) -> bool {
    let (p, t) = (pattern.to_lowercase(), title.to_lowercase());
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 { return p == t; }
    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() { continue; }
        match t[pos..].find(part) {
            Some(f) => { if i == 0 && f != 0 { return false; } pos += f + part.len(); }
            None => return false,
        }
    }
    parts.last().is_some_and(|l| l.is_empty() || t.ends_with(l))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequenz() {
        let f = |k: &str| match k { "UserName" => "erika".into(), "Password" => "p{w}".into(), _ => String::new() };
        assert_eq!(parse("{USERNAME}{TAB}{PASSWORD}{ENTER}", f), vec![Act::Text("erika".into()), Act::Key(VK_TAB_), Act::Text("p{w}".into()), Act::Key(VK_ENTER_)]);
        assert_eq!(parse("a{{}b{}}~{DELAY 200}", |_| String::new()), vec![Act::Text("a{b}".into()), Act::Key(VK_ENTER_), Act::Delay(200)]);
        let z = |k: &str| if k == crate::totp::CODE_FIELD { "123456".into() } else { String::new() };
        assert_eq!(parse("{TOTP}{ENTER}", z), vec![Act::Text("123456".into()), Act::Key(VK_ENTER_)]);
        assert_eq!(parse("{TimeOtp}", z), vec![Act::Text("123456".into())]);
        assert!(wildcard("*Amazon*", "Anmelden – Amazon.de – Mozilla Firefox"));
        assert!(!wildcard("Amazon*", "Anmelden – Amazon.de"));
    }
}
