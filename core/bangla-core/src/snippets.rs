//! Pure-Rust, zero-dependency dynamic snippet placeholder expander (`{date}`, `{date_bn}`,
//! `{time}`, `{time_bn}`, `{year}`) for AutoCorrect templates.

use std::time::{SystemTime, UNIX_EPOCH};

const BN_MONTHS: &[&str] = &[
    "জানুয়ারি",
    "ফেব্রুয়ারি",
    "মার্চ",
    "এপ্রিল",
    "মে",
    "জুন",
    "জুলাই",
    "আগস্ট",
    "সেপ্টেম্বর",
    "অক্টোবর",
    "নভেম্বর",
    "ডিসেম্বর",
];

/// Expands supported dynamic template placeholders in `template` using UTC/system clock.
///
/// Supports `{date}` (`YYYY-MM-DD`), `{date_bn}` (`২৬ ডিসেম্বর ২০২৬`), `{time}` (`HH:MM`),
/// `{time_bn}` (`১২:৩০`), and `{year}` (`YYYY`). Unknown braces are left untouched.
pub fn expand_snippet_placeholders(template: &str, unix_secs: u64) -> String {
    if !template.contains('{') {
        return template.to_owned();
    }
    let (year, month, day, hour, minute) = civil_from_unix_secs(unix_secs);
    let mut out = template.to_owned();
    if out.contains("{date_bn}") {
        let month_bn = BN_MONTHS
            .get((month as usize).saturating_sub(1))
            .copied()
            .unwrap_or("");
        let formatted = format!(
            "{} {} {}",
            to_bengali_digits(&day.to_string()),
            month_bn,
            to_bengali_digits(&year.to_string())
        );
        out = out.replace("{date_bn}", &formatted);
    }
    if out.contains("{date}") {
        let formatted = format!("{year:04}-{month:02}-{day:02}");
        out = out.replace("{date}", &formatted);
    }
    if out.contains("{time_bn}") {
        let formatted = to_bengali_digits(&format!("{hour:02}:{minute:02}"));
        out = out.replace("{time_bn}", &formatted);
    }
    if out.contains("{time}") {
        let formatted = format!("{hour:02}:{minute:02}");
        out = out.replace("{time}", &formatted);
    }
    if out.contains("{year}") {
        out = out.replace("{year}", &format!("{year:04}"));
    }
    out
}

/// Converts ASCII digits `'0'..='9'` into Bengali Unicode digits `'০'..='৯'`.
pub fn to_bengali_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32('০' as u32 + (c as u32 - '0' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

/// Converts Bengali Unicode digits `'০'..='৯'` into ASCII digits `'0'..='9'`.
pub fn to_ascii_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '০'..='৯' => char::from_u32('0' as u32 + (c as u32 - '০' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// Howard Hinnant's exact civil-from-days calendar conversion (UTC, zero dependencies).
fn civil_from_unix_secs(unix_secs: u64) -> (i64, u32, u32, u32, u32) {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = (rem / 3_600) as u32;
    let minute = ((rem % 3_600) / 60) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32, hour, minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_date_time_and_digits_cleanly() {
        // 2026-12-26 12:30:00 UTC
        let ts = 1_798_288_200;
        let out = expand_snippet_placeholders("আজ {date_bn} ({date}) {time_bn} {year}", ts);
        assert!(out.contains("ডিসেম্বর"), "got {out}");
        assert!(out.contains("2026-12-26"), "got {out}");
        assert!(out.contains("২০২৬"), "got {out}");
        assert!(out.contains("12:30") || out.contains("১২:৩০"), "got {out}");
        assert_eq!(to_bengali_digits("0123456789"), "০১২৩৪৫৬৭৮৯");
        assert_eq!(to_ascii_digits("০১২৩৪৫৬৭৮৯"), "0123456789");
    }
}
