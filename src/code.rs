//! Bir mailin ham halinden doğrulama kodunu bulur. Emin değilse hiçbir şey
//! göstermez: yanlış bir sayı, hiç göstermemekten kötüdür.

use windows::Win32::Globalization::{MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// Mailin doğrulama maili olduğunu gösteren sözler.
const STRONG: [&str; 26] = [
    "doğrulama", "dogrulama", "onay kod", "güvenlik kod", "guvenlik kod", "giriş kod", "giris kod", "tek kullanımlık",
    "tek seferlik", "oturum aç", "şifre sıfırla", "erişim kod", "verification", "verify", "security code", "login code",
    "log-in code", "sign-in", "sign in", "one-time", "one time", "otp", "passcode", "authentication", "access code",
    "confirmation code",
];
/// Kodun yanında duran sözler.
const NEAR: [&str; 7] = ["kod", "code", "otp", "pin", "şifre", "password", "parola"];
/// Bunların ardından gelen sayı doğrulama kodu değildir.
const NOT: [&str; 22] = [
    "sipariş", "siparis", "order", "takip", "tracking", "fatura", "invoice", "kupon", "coupon", "indirim", "discount",
    "promo", "posta kodu", "zip", "referans", "reference", "tel", "phone", "müşteri no", "ticket", "₺", "$",
];

pub struct Found {
    pub from: String,
    pub code: String,
}

pub fn find(raw: &[u8]) -> Option<Found> {
    let (head, body) = split(raw);
    let head = headers(head);
    let subject = words(get(&head, "subject"));
    let (mut plain, mut html) = (String::new(), String::new());
    texts(&head, body, 0, &mut plain, &mut html);
    let html = strip(&html);
    // Bazı maillerin düz yazısı "tarayıcıda aç"tan ibarettir, o zaman HTML'ye bakılır.
    let code = [&plain, &html].into_iter().find_map(|t| pick(&subject, t))?;
    Some(Found { from: sender(get(&head, "from")), code })
}

/// En olası kod ya da hiçbiri.
fn pick(subject: &str, text: &str) -> Option<String> {
    let all: Vec<char> = format!("{subject}\n{text}").chars().filter(|c| !INVISIBLE.contains(c)).collect();
    let low: Vec<char> = all.iter().map(|c| lower(*c)).collect();
    let whole: String = low.iter().collect();
    if !STRONG.iter().any(|w| whole.contains(w)) {
        return None;
    }
    let best = candidates(&all).into_iter().map(|c| (score(&low, &c), c)).filter(|(s, _)| *s > 20);
    // Eşitlikte önce gelen.
    best.reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, c)| c.code)
}

const INVISIBLE: [char; 6] = ['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}', '\u{ad}', '\u{34f}'];

/// Harf sayısını değiştirmeden küçültür, yerler kaymasın.
fn lower(c: char) -> char {
    if c == 'İ' { 'i' } else { c.to_lowercase().next().unwrap_or(c) }
}

struct Candidate {
    code: String,
    from: usize,
    to: usize,
}

fn candidates(t: &[char]) -> Vec<Candidate> {
    let mut out = Vec::new();
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i < t.len() {
        if !joins(t[i]) {
            i += 1;
            continue;
        }
        // Boşluksuz parça: "123456", "G-123456", "ABC-123", "12.345,00".
        let end = |from: usize| (from..t.len()).find(|j| t[*j].is_whitespace()).unwrap_or(t.len());
        let stop = end(i);
        let mut word: String = t[i..stop].iter().collect();
        word.truncate(word.trim_end_matches(|c: char| !joins(c)).len());
        let mut to = i + word.chars().count();
        let before = if i == 0 { ' ' } else { t[i - 1] };
        let digits = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
        // Aralıklı yazılanlar: "123 456" ve "1 2 3 4 5 6".
        if digits(&word) && word.len() <= 4 && to == stop {
            let size = word.len();
            let mut at = stop;
            let mut joined = word.clone();
            while at < t.len() && joined.len() < 9 {
                let gap = t[at..].iter().take_while(|c| **c == ' ' || (size == 1 && c.is_whitespace())).count();
                let far = end(at + gap);
                let next: String = t[at + gap..far].iter().collect();
                let clean = next.trim_end_matches(['.', ',', ')', '"']);
                if gap == 0 || gap > 8 || !digits(clean) || clean.len() != size {
                    break;
                }
                joined += clean;
                at = far;
                to = at - (next.len() - clean.len());
            }
            let fine = if size == 1 { (4..=8).contains(&joined.len()) } else { size > 2 && joined.len() == size * 2 };
            if joined.len() > size {
                if fine {
                    out.push(Candidate { code: joined, from: i, to });
                }
                i = to.max(stop);
                continue;
            }
        }
        if let Some(code) = token(&word).filter(|_| !"/=@#&+.,$€₺-".contains(before)) {
            // "Kodunuz:123456": söz adayın önünde sayılsın.
            let from = i + word.rfind(':').map_or(0, |p| word[..=p].chars().count());
            out.push(Candidate { code, from, to });
        }
        i = stop.max(i + 1);
    }
    out
}

/// Tek parça halinde yazılmış bir kod mu.
fn token(w: &str) -> Option<String> {
    // "Kodunuz:123456" gibi bitişik yazımlar.
    let w = w.rsplit_once(':').filter(|(a, _)| a.chars().all(char::is_alphabetic)).map_or(w, |p| p.1);
    let w = w.trim_matches(|c: char| !c.is_alphanumeric());
    let plain = |w: &str| w.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase());
    let has_digit = |w: &str| w.bytes().any(|b| b.is_ascii_digit());
    let number = |w: &str| (4..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_digit());
    if number(w) {
        return Some(w.into());
    }
    match w.split('-').collect::<Vec<_>>()[..] {
        // Google'ın baştaki harfi kutuya yazılmaz.
        ["G", n] if number(n) => Some(n.into()),
        [a, b] if a.len() == 3 && b.len() == 3 && number(&format!("{a}{b}")) => Some(format!("{a}{b}")),
        [a, b] if a.len() == b.len() && (3..=5).contains(&a.len()) && plain(a) && plain(b) => Some(w.into()),
        [a] if (5..=8).contains(&a.len()) && plain(a) && has_digit(a) => Some(a.into()),
        _ => None,
    }
}

fn score(low: &[char], c: &Candidate) -> i32 {
    let before: String = low[c.from.saturating_sub(90)..c.from].iter().collect();
    let after: String = low[c.to..(c.to + 45).min(low.len())].iter().collect();
    let close: String = low[c.from.saturating_sub(28)..c.from].iter().collect();
    let count = |s: &str| s.chars().count() as i32;
    let ahead = NEAR.iter().filter_map(|w| before.rfind(w).map(|p| 100 - count(&before[p..]))).max();
    let behind = NEAR.iter().filter_map(|w| after.find(w).map(|p| 80 - count(&after[..p]))).max();
    let near = ahead.max(behind).unwrap_or(0).max(0);
    let line_start = low[..c.from].iter().rev().take_while(|x| **x != '\n').all(|x| x.is_whitespace());
    let line_end = low[c.to..].iter().take_while(|x| **x != '\n').all(|x| x.is_whitespace() || *x == '.');
    let digits = c.code.bytes().all(|b| b.is_ascii_digit());
    let year = c.code.len() == 4 && (c.code.starts_with("19") || c.code.starts_with("20"));
    // Harfli parçalar kısaltma da olabilir, yanında "kod" sözü şart.
    if !digits && near < 40 {
        return 0;
    }
    near + if line_start && line_end { 35 } else { 0 } + if c.code.len() == 6 { 10 } else { 0 }
        - if year { 60 } else { 0 }
        - if NOT.iter().any(|w| close.contains(w)) { 100 } else { 0 }
}

fn sender(from: String) -> String {
    let from = words(from);
    let (name, address) = from.split_once('<').unwrap_or(("", &from));
    let name = name.trim().trim_matches('"').trim();
    let domain = address.rsplit('@').next().unwrap_or("").trim_end_matches('>').trim();
    let shown = if name.is_empty() { domain } else { name };
    shown.chars().filter(|c| !c.is_control()).take(28).collect::<String>().trim().to_string()
}

type Headers = Vec<(String, String)>;

fn split(raw: &[u8]) -> (&[u8], &[u8]) {
    let at = |mark: &[u8]| raw.windows(mark.len()).position(|w| w == mark).map(|p| (p, p + mark.len()));
    match (at(b"\r\n\r\n"), at(b"\n\n")) {
        (Some(a), Some(b)) if b.0 < a.0 => (&raw[..b.0], &raw[b.1..]),
        (Some(a), _) | (None, Some(a)) => (&raw[..a.0], &raw[a.1..]),
        _ => (raw, &[]),
    }
}

fn headers(raw: &[u8]) -> Headers {
    let mut out: Headers = Vec::new();
    for line in String::from_utf8_lossy(raw).lines() {
        if line.starts_with([' ', '\t']) {
            if let Some(h) = out.last_mut() {
                h.1 += " ";
                h.1 += line.trim();
            }
        } else if let Some((k, v)) = line.split_once(':') {
            out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    out
}

fn get(h: &Headers, name: &str) -> String {
    h.iter().find(|x| x.0 == name).map(|x| x.1.clone()).unwrap_or_default()
}

/// Content-Type içindeki charset ve boundary.
fn parameter(value: &str, name: &str) -> Option<String> {
    let at = value.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
    let rest = &value[at..];
    let v = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next(),
        None => rest.split([';', ' ']).next(),
    };
    v.map(str::to_string)
}

fn texts(head: &Headers, body: &[u8], depth: u32, plain: &mut String, html: &mut String) {
    let kind = get(head, "content-type");
    let low = kind.to_ascii_lowercase();
    if low.starts_with("multipart/") {
        let Some(mark) = parameter(&kind, "boundary").filter(|m| !m.is_empty() && depth < 6) else { return };
        for part in parts(body, format!("--{mark}").as_bytes()) {
            let (h, b) = split(part);
            texts(&headers(h), b, depth + 1, plain, html);
        }
        return;
    }
    let to = match low.as_str() {
        l if l.starts_with("text/html") => html,
        l if l.starts_with("text/plain") || l.is_empty() => plain,
        _ => return,
    };
    let bytes = match get(head, "content-transfer-encoding").to_ascii_lowercase().as_str() {
        "base64" => base64(body),
        "quoted-printable" => quoted(body, false),
        _ => body.to_vec(),
    };
    to.push_str(&decode(&bytes, &parameter(&kind, "charset").unwrap_or_default()));
    to.push('\n');
}

/// Sınır satırlarının arasındaki parçalar.
fn parts<'a>(body: &'a [u8], mark: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut start = None;
    let mut at = 0;
    for line in body.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(mark) {
            if let Some(s) = start {
                out.push(&body[s..at]);
            }
            start = (!line[mark.len()..].starts_with(b"--")).then_some(at + line.len());
        }
        at += line.len();
    }
    // Yalnızca başı indirilen mailin son parçası yarım kalır.
    out.extend(start.map(|s| &body[s..]));
    out
}

fn base64(b: &[u8]) -> Vec<u8> {
    let (mut out, mut hold, mut bits) = (Vec::new(), 0u32, 0);
    for c in b {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        hold = (hold << 6 | v as u32) & 0xFF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((hold >> bits) as u8);
        }
    }
    out
}

fn quoted(b: &[u8], header: bool) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'=' {
            let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
            // Satır sonundaki "=" satırın sürdüğünü söyler.
            let rest = b[i + 1..].iter().position(|c| *c == b'\n').unwrap_or(b.len() - i - 1);
            i += rest + 2;
            continue;
        }
        out.push(if header && b[i] == b'_' { b' ' } else { b[i] });
        i += 1;
    }
    out
}

fn decode(b: &[u8], charset: &str) -> String {
    let page = match charset.to_ascii_lowercase().as_str() {
        "iso-8859-9" | "latin5" => 28599,
        "windows-1254" | "cp1254" => 1254,
        "iso-8859-1" | "windows-1252" => 1252,
        "iso-8859-15" => 28605,
        _ => return String::from_utf8_lossy(b).into_owned(),
    };
    let mut wide = vec![0u16; b.len()];
    let n = unsafe { MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut wide)) };
    String::from_utf16_lossy(&wide[..n.max(0) as usize])
}

/// Başlıktaki "=?UTF-8?B?…?=" parçaları.
fn words(s: String) -> String {
    let (mut out, mut rest, mut coded) = (String::new(), s.as_str(), false);
    while let Some(at) = rest.find("=?") {
        let bits: Vec<&str> = rest[at + 2..].splitn(4, '?').collect();
        let [charset, how, data, tail] = bits[..] else { break };
        let Some(tail) = tail.strip_prefix('=') else { break };
        // İki kodlu parçanın arasındaki boşluk yazıya dahil değildir.
        if !(coded && rest[..at].trim().is_empty()) {
            out += &rest[..at];
        }
        let bytes = if how.eq_ignore_ascii_case("b") { base64(data.as_bytes()) } else { quoted(data.as_bytes(), true) };
        out += &decode(&bytes, charset);
        (rest, coded) = (tail, true);
    }
    out + rest
}

fn strip(html: &str) -> String {
    let low = html.to_ascii_lowercase();
    let (mut out, mut i) = (String::new(), 0);
    while i < html.len() {
        let Some(open) = low[i..].find('<').map(|p| p + i) else {
            out += &html[i..];
            break;
        };
        out += &html[i..open];
        let skip = [("<style", "</style"), ("<script", "</script"), ("<title", "</title"), ("<!--", "-->")];
        let hidden = skip.iter().find(|s| low[open..].starts_with(s.0));
        let from = hidden.map_or(open, |s| low[open..].find(s.1).map_or(html.len(), |p| p + open));
        i = low[from..].find('>').map_or(html.len(), |p| p + from + 1);
        let tag = low[open + 1..].trim_start_matches('/');
        let block = ["p", "div", "td", "tr", "table", "br", "h1", "h2", "h3", "h4", "li", "center"];
        let name = tag.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        out.push_str(if block.contains(&name) { "\n" } else if name == "span" { " " } else { "" });
    }
    entities(&out)
}

fn entities(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let end = rest.bytes().take(10).position(|b| b == b';');
        let known = end.and_then(|e| match &rest[1..e] {
            "nbsp" | "zwnj" => Some(' '),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            n => {
                let n = n.strip_prefix('#')?;
                let v = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                char::from_u32(v?)
            }
        });
        match (known, end) {
            (Some(c), Some(e)) => {
                out.push(if c == '\u{a0}' { ' ' } else { c });
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(subject: &str, text: &str) -> Option<String> {
        pick(subject, text)
    }

    #[test]
    fn finds_real_looking_codes() {
        for (subject, text, want) in [
            ("GitHub", "Verification code: 048213\n\nThis code is valid for 15 minutes.", "048213"),
            ("482913 is your Instagram code", "Someone tried to sign in to your account.", "482913"),
            ("Google doğrulama kodu", "G-739201 Google doğrulama kodunuzdur.", "739201"),
            ("Discord", "Your Discord verification code is: 7K4QZP", "7K4QZP"),
            ("Slack confirmation code: ABC-D3F", "Enter it. © 2026 Slack, 94105", "ABC-D3F"),
            ("Güvenlik kodunuz", "DOĞRULAMA KODU\n\n 1 2 3 4 5 6 \n\n2026 İstanbul 34394", "123456"),
            ("Tek kullanımlık şifreniz", "Şifreniz 123 456. 3 dakika geçerlidir.", "123456"),
            ("Giriş kodu", "Merhaba,\nGiriş kodunuz:\n\n4821\n\n© 2026 Şirket A.Ş.", "4821"),
            ("Steam", "Sign in code R4T2K\nRequest from Turkey 2026-12-23 10:22", "R4T2K"),
            ("Doğrulama", "Doğrulama kodunuz:551203\nSipariş no: 99887766", "551203"),
        ] {
            assert_eq!(code(subject, text).as_deref(), Some(want), "{subject}");
        }
    }

    #[test]
    fn stays_silent_when_unsure() {
        for (subject, text) in [
            ("Yılbaşı indirimi", "İndirim kodu: YAZ2026 ile 500 TL kazan. 123456"),
            ("Siparişiniz yolda", "Sipariş no: 48291033 Takip kodu: 55667788"),
            ("Verify your email", "Click the link: https://a.com/verify/482913?t=99887766 © 2026 Company"),
            ("Yeni oturum açıldı", "Saat 10:22, IP 192.168.1.10, 23.12.2026. Tel +90 5321234567"),
            ("Please verify", "Your order 48291033 shipped to 34394 ISTANBUL"),
        ] {
            assert_eq!(code(subject, text), None, "{subject}");
        }
    }

    #[test]
    fn reads_encoded_mail() {
        let mail = "From: =?UTF-8?B?xLDFnyBCYW5rYXPEsQ==?= <bilgi@banka.com>\r\nSubject: =?iso-8859-9?Q?G=FCvenlik_?=\r\n =?iso-8859-9?Q?kodunuz?=\r\n\
            Content-Type: multipart/alternative;\r\n boundary=\"x1\"\r\n\r\n--x1\r\nContent-Type: text/plain\r\n\r\nTarayicida ac\r\n--x1\r\n\
            Content-Type: text/html; charset=windows-1254\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
            <style>.a{color:#123456}</style><p>G=FCvenlik kodu=\r\nnuz&nbsp;:</p><td><b>9</b><b>0</b><b>4</b><b>117</b></td>\r\n--x1--\r\n";
        let f = find(mail.as_bytes()).unwrap();
        assert_eq!((f.from.as_str(), f.code.as_str()), ("İş Bankası", "904117"));
        let b64 = "From: no-reply@site.com\nSubject: Login\nContent-Transfer-Encoding: base64\n\nWW91ciBsb2dpbiBjb2RlOiA3NzEyMDk=";
        let f = find(b64.as_bytes()).unwrap();
        assert_eq!((f.from.as_str(), f.code.as_str()), ("site.com", "771209"));
        // Bozuk girdiler çökertmez.
        for bad in ["", "=?", "a: =?x?b?", "Content-Type: multipart/x; boundary=\n\n--", "Subject: verify code\n\n&#99999999; <ş", "a: =\n\n="] {
            let _ = find(bad.as_bytes());
        }
        let mut noise = mail.as_bytes().to_vec();
        for i in 0..noise.len() {
            noise[i] ^= 0x91;
            let _ = find(&noise);
            noise[i] ^= 0x91;
            let _ = find(&noise[..i]);
        }
    }
}
