//! Pure-Rust, zero-dependency dynamic snippet placeholder expander (`{date}`, `{date_bn}`,
//! `{time}`, `{time_bn}`, `{year}`) for AutoCorrect templates.

#[cfg(unix)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_UTC_OFFSET_SECS: i32 = 18 * 3_600;
static LOCAL_UTC_OFFSET_SECS: AtomicI32 = AtomicI32::new(0);
#[cfg(unix)]
static LAST_UNIX_TZ_SYNC_SECS: AtomicU64 = AtomicU64::new(0);
#[cfg(unix)]
const UNIX_TZ_SYNC_INTERVAL_SECS: u64 = 60;
#[cfg(unix)]
const MAX_TZIF_BYTES: u64 = 64 * 1024;

/// Sets the process-wide local UTC offset in seconds (e.g. `+21_600` for UTC+06:00).
/// Clamped safely to `[-18h, +18h]` with zero allocations or `unsafe`.
pub fn set_local_utc_offset_secs(offset_secs: i32) {
    LOCAL_UTC_OFFSET_SECS.store(
        offset_secs.clamp(-MAX_UTC_OFFSET_SECS, MAX_UTC_OFFSET_SECS),
        Ordering::Release,
    );
}

/// Returns the configured process-wide local UTC offset in seconds (default `0` / UTC).
pub fn local_utc_offset_secs() -> i32 {
    LOCAL_UTC_OFFSET_SECS.load(Ordering::Acquire)
}

/// Parses the UTC offset (in seconds east of UTC) active at `now_secs` from a TZif v2/v3/v4 blob.
/// Uses strictly checked arithmetic and bounds-checked slices with zero `unsafe` or panics.
pub fn parse_tzif_utc_offset_at(bytes: &[u8], now_secs: i64) -> Option<i32> {
    fn read_u32_be(buf: &[u8], off: usize) -> Option<usize> {
        let arr: [u8; 4] = buf.get(off..off.checked_add(4)?)?.try_into().ok()?;
        Some(u32::from_be_bytes(arr) as usize)
    }

    if bytes.get(0..4)? != b"TZif" {
        return None;
    }
    let version = *bytes.get(4)?;
    if version != b'2' && version != b'3' && version != b'4' {
        return None;
    }
    let isut1 = read_u32_be(bytes, 20)?;
    let isstd1 = read_u32_be(bytes, 24)?;
    let leap1 = read_u32_be(bytes, 28)?;
    let time1 = read_u32_be(bytes, 32)?;
    let type1 = read_u32_be(bytes, 36)?;
    let char1 = read_u32_be(bytes, 40)?;
    let v1_body = time1
        .checked_mul(5)?
        .checked_add(type1.checked_mul(6)?)?
        .checked_add(char1)?
        .checked_add(leap1.checked_mul(8)?)?
        .checked_add(isstd1)?
        .checked_add(isut1)?;
    let h2 = 44usize.checked_add(v1_body)?;
    if bytes.get(h2..h2.checked_add(4)?)? != b"TZif" {
        return None;
    }
    let time2 = read_u32_be(bytes, h2.checked_add(32)?)?;
    let type2 = read_u32_be(bytes, h2.checked_add(36)?)?;
    if type2 == 0 {
        return None;
    }
    let times_start = h2.checked_add(44)?;
    let idx_start = times_start.checked_add(time2.checked_mul(8)?)?;
    let types_start = idx_start.checked_add(time2)?;
    let mut chosen_type = 0usize;
    for i in 0..time2 {
        let t_off = times_start.checked_add(i.checked_mul(8)?)?;
        let t_arr: [u8; 8] = bytes.get(t_off..t_off.checked_add(8)?)?.try_into().ok()?;
        let ts = i64::from_be_bytes(t_arr);
        if ts <= now_secs {
            chosen_type = *bytes.get(idx_start.checked_add(i)?)? as usize;
        } else {
            break;
        }
    }
    if chosen_type >= type2 {
        chosen_type = 0;
    }
    let tt_off = types_start.checked_add(chosen_type.checked_mul(6)?)?;
    let tt_entry = bytes.get(tt_off..tt_off.checked_add(6)?)?;
    let off_arr: [u8; 4] = tt_entry.get(0..4)?.try_into().ok()?;
    Some(i32::from_be_bytes(off_arr))
}

/// Syncs the process-wide local UTC offset from `/etc/localtime` on Unix (Linux/macOS),
/// throttled to at most once every 60 seconds so hot reload paths stay cheap.
/// No-op on non-Unix platforms (Windows adapters sync via `GetTimeZoneInformation`).
#[cfg(unix)]
pub fn sync_unix_local_timezone_offset() {
    let now = now_unix_secs();
    let last = LAST_UNIX_TZ_SYNC_SECS.load(Ordering::Relaxed);
    if last > 0 && now.saturating_sub(last) < UNIX_TZ_SYNC_INTERVAL_SECS {
        return;
    }
    LAST_UNIX_TZ_SYNC_SECS.store(now, Ordering::Relaxed);

    let path = "/etc/localtime";
    let Ok(meta) = std::fs::metadata(path) else {
        return;
    };
    if !meta.is_file() || meta.len() > MAX_TZIF_BYTES {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    if let Some(offset) = parse_tzif_utc_offset_at(&bytes, now as i64) {
        set_local_utc_offset_secs(offset);
    }
}

#[cfg(not(unix))]
pub fn sync_unix_local_timezone_offset() {}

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

/// Expands supported dynamic template placeholders in `template` using the process local UTC offset
/// (populated by platform adapters via [`set_local_utc_offset_secs`], defaulting to UTC `0`).
///
/// Supports `{date}` (`YYYY-MM-DD`), `{date_bn}` (`২৬ ডিসেম্বর ২০২৬`), `{time}` (`HH:MM`),
/// `{time_bn}` (`১২:৩০`), and `{year}` (`YYYY`). Unknown braces are left untouched.
pub fn expand_snippet_placeholders(template: &str, unix_secs: u64) -> String {
    expand_snippet_placeholders_with_offset(template, unix_secs, local_utc_offset_secs())
}

/// Expands supported dynamic template placeholders using an explicit UTC offset in seconds.
pub fn expand_snippet_placeholders_with_offset(
    template: &str,
    unix_secs: u64,
    utc_offset_secs: i32,
) -> String {
    if !template.contains('{') {
        return template.to_owned();
    }
    let clamped_offset = utc_offset_secs.clamp(-MAX_UTC_OFFSET_SECS, MAX_UTC_OFFSET_SECS);
    let shifted_secs = (i128::from(unix_secs) + i128::from(clamped_offset)).max(0) as u64;
    let (year, month, day, hour, minute) = civil_from_unix_secs(shifted_secs);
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

        // Bangladesh Standard Time (UTC+06:00 = +21_600s) rolls 2026-12-26 12:30 UTC -> 18:30 local
        let bd = expand_snippet_placeholders_with_offset("{date} {time} {time_bn}", ts, 21_600);
        assert_eq!(bd, "2026-12-26 18:30 ১৮:৩০");

        // Late-night UTC rolls date forward cleanly under UTC+06:00
        let late_ts = 1_798_322_400; // 2026-12-26 22:00:00 UTC -> 2026-12-27 04:00:00 +06:00
        let bd_next =
            expand_snippet_placeholders_with_offset("{date} {date_bn} {time}", late_ts, 21_600);
        assert_eq!(bd_next, "2026-12-27 ২৭ ডিসেম্বর ২০২৬ 04:00");

        assert_eq!(to_bengali_digits("0123456789"), "০১২৩৪৫৬৭৮৯");
        assert_eq!(to_ascii_digits("০১২৩৪৫৬৭৮৯"), "0123456789");
    }

    #[test]
    fn parses_tzif_v2_fixed_and_dst_offsets_safely() {
        let mut buf = Vec::new();
        // Minimal v1 header (all zero counts) + empty v1 body.
        buf.extend_from_slice(b"TZif2");
        buf.resize(44, 0);
        // v2 header with 2 transitions and 2 ttinfo entries.
        let h2 = buf.len();
        buf.extend_from_slice(b"TZif2");
        buf.resize(h2 + 44, 0);
        buf[h2 + 32..h2 + 36].copy_from_slice(&2u32.to_be_bytes()); // timecnt = 2
        buf[h2 + 36..h2 + 40].copy_from_slice(&2u32.to_be_bytes()); // typecnt = 2
                                                                    // Transition timestamps: 1000 -> type 1 (+06:00), 2000 -> type 0 (+05:00).
        buf.extend_from_slice(&1_000i64.to_be_bytes());
        buf.extend_from_slice(&2_000i64.to_be_bytes());
        buf.push(1);
        buf.push(0);
        // ttinfo[0] = +18_000s (+05:00), ttinfo[1] = +21_600s (+06:00)
        buf.extend_from_slice(&18_000i32.to_be_bytes());
        buf.extend_from_slice(&[0, 0]);
        buf.extend_from_slice(&21_600i32.to_be_bytes());
        buf.extend_from_slice(&[1, 0]);

        assert_eq!(parse_tzif_utc_offset_at(&buf, 500), Some(18_000));
        assert_eq!(parse_tzif_utc_offset_at(&buf, 1_500), Some(21_600));
        assert_eq!(parse_tzif_utc_offset_at(&buf, 2_500), Some(18_000));
        // Truncated or malformed blobs must return None without panicking.
        assert_eq!(parse_tzif_utc_offset_at(b"bad", 0), None);
        assert_eq!(parse_tzif_utc_offset_at(&buf[..buf.len() - 1], 1_500), None);
    }
}
