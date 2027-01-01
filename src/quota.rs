//! Antigravity kotası: kurulu `agy` komutuna sorulur, anahtar veya dosya okunmaz.

#[derive(Clone, Debug, PartialEq)]
pub struct Quota {
    pub gemini: bool,
    pub week: bool,
    pub left: u8,
    pub resets: u64,
}

pub fn parse(text: &str) -> Vec<Quota> {
    let mut quotas: Vec<Quota> = text.lines().filter_map(parse_line).collect();
    quotas.sort_by_key(|q| (!q.gemini, q.week));
    quotas
}

fn parse_line(line: &str) -> Option<Quota> {
    let mut parts = line.split('\t');
    let (Some(model), Some(window), Some(pct), Some(ts), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return None;
    };

    let model = model.trim();
    let gemini = if model.eq_ignore_ascii_case("Gemini Models") {
        true
    } else if model.eq_ignore_ascii_case("Claude and GPT models")
        || model.eq_ignore_ascii_case("Claude and GPT")
    {
        false
    } else {
        return None;
    };

    let window = window.trim();
    let week = if window.eq_ignore_ascii_case("Weekly Limit Remaining") {
        true
    } else if window.eq_ignore_ascii_case("Five Hour Limit Remaining") {
        false
    } else {
        return None;
    };

    let raw_pct = pct.trim().strip_suffix('%')?;
    if raw_pct.is_empty() || !raw_pct.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let left: u8 = raw_pct.parse().ok()?;
    if left > 100 {
        return None;
    }

    // Kota hiç harcanmamışken yenilenme anı boş gelir; 0 "an yok" demektir.
    let resets = match ts.trim() {
        "" if left == 100 => 0,
        ts => parse_iso8601_utc_ms(ts)?,
    };

    Some(Quota {
        gemini,
        week,
        left,
        resets,
    })
}

fn parse_iso8601_utc_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }

    let year = parse_digits(&b[0..4])?;
    let month = parse_digits(&b[5..7])?;
    let day = parse_digits(&b[8..10])?;
    let hour = parse_digits(&b[11..13])?;
    let minute = parse_digits(&b[14..16])?;
    let second = parse_digits(&b[17..19])?;

    if year < 1970
        || !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }

    let y = if month <= 2 { year - 1 } else { year } as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = u64::try_from(era * 146_097 + doe as i64 - 719_468).ok()?;

    let secs = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(secs * 1_000)
}

fn parse_digits(bytes: &[u8]) -> Option<u64> {
    let mut acc = 0u64;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + u64::from(b - b'0');
    }
    Some(acc)
}

fn is_leap_year(year: u64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Komutu görünmeden çalıştırır; kurulu değilse boş döner.
pub fn read() -> Vec<Quota> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return Vec::new() };
    let agy = std::path::Path::new(&local).join(r"agy\bin\agy.exe");
    let out = std::process::Command::new(agy).arg("usage").creation_flags(NO_WINDOW).output();
    out.map_or_else(|_| Vec::new(), |o| parse(&String::from_utf8_lossy(&o.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_all_four_buckets() {
        let input = "\
Claude and GPT models\tWeekly Limit Remaining\t80%\t2027-01-06T14:26:58Z
Gemini Models\tWeekly Limit Remaining\t46%\t2026-12-31T14:49:45Z
Claude and GPT models\tFive Hour Limit Remaining\t100%\t2026-12-30T16:10:19Z
Gemini Models\tFive Hour Limit Remaining\t0%\t2026-12-30T16:10:19Z
";
        let got = parse(input);
        assert_eq!(
            got,
            vec![
                Quota {
                    gemini: true,
                    week: false,
                    left: 0,
                    resets: 1_798_647_019_000,
                },
                Quota {
                    gemini: true,
                    week: true,
                    left: 46,
                    resets: 1_798_728_585_000,
                },
                Quota {
                    gemini: false,
                    week: false,
                    left: 100,
                    resets: 1_798_647_019_000,
                },
                Quota {
                    gemini: false,
                    week: true,
                    left: 80,
                    resets: 1_799_245_618_000,
                },
            ]
        );
    }

    #[test]
    fn an_untouched_limit_has_no_reset_time() {
        let got = parse("Gemini Models\tFive Hour Limit Remaining\t100%\t\n");
        assert_eq!(got, vec![Quota { gemini: true, week: false, left: 100, resets: 0 }]);
        assert!(parse("Gemini Models\tFive Hour Limit Remaining\t50%\t\n").is_empty());
    }

    #[test]
    fn skips_malformed_lines() {
        let input = "\
Model\tWindow\tRemaining\tResets
empty or spaces
Gemini Models\tWeekly Limit Remaining\t46%\t2026-12-31T14:49:45Z\textra
Unknown Model\tWeekly Limit Remaining\t50%\t2026-12-31T14:49:45Z
Gemini Models\tDaily Limit Remaining\t50%\t2026-12-31T14:49:45Z
Gemini Models\tWeekly Limit Remaining\t101%\t2026-12-31T14:49:45Z
Gemini Models\tWeekly Limit Remaining\t+46%\t2026-12-31T14:49:45Z
Gemini Models\tWeekly Limit Remaining\t46\t2026-12-31T14:49:45Z
Gemini Models\tWeekly Limit Remaining\t46%\t2026-02-29T14:49:45Z
Gemini Models\tWeekly Limit Remaining\t46%\t2026-12-31T24:00:00Z
Gemini Models\tWeekly Limit Remaining\t46%\t1969-12-31T23:59:59Z
Gemini Models\tWeekly Limit Remaining\t46%\t2026-12-31T14:49:45+00:00
Gemini Models\tWeekly Limit Remaining\t46%\t2026-12-31T14:49:45Z
";
        let got = parse(input);
        assert_eq!(
            got,
            vec![Quota {
                gemini: true,
                week: true,
                left: 46,
                resets: 1_798_728_585_000,
            }]
        );
    }

    #[test]
    fn parses_epoch_and_leap_years() {
        assert_eq!(parse_iso8601_utc_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601_utc_ms("2000-02-29T00:00:00Z"),
            Some(11_016 * 86_400_000)
        );
        assert_eq!(parse_iso8601_utc_ms("2100-02-29T00:00:00Z"), None);
        assert_eq!(parse_iso8601_utc_ms("2024-02-29T23:59:59Z"), Some(1_709_251_199_000));
    }
}
