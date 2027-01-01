use std::time::{Duration, SystemTime, UNIX_EPOCH};

const WEEKDAYS: [&[u8]; 7] = [b"Thu", b"Fri", b"Sat", b"Sun", b"Mon", b"Tue", b"Wed"];
const MONTHS: [&[u8]; 12] = [
    b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
];

/// Parse the IMF-fixdate subset of RFC 9110 §5.6.7. Arithmetic stays in UTC
/// and supports dates on either side of the Unix epoch.
pub(super) fn parse_http_date(value: &[u8]) -> Option<SystemTime> {
    if value.len() != 29
        || &value[3..5] != b", "
        || [value[7], value[11], value[16], value[25]] != *b"    "
        || value[19] != b':'
        || value[22] != b':'
        || !value[26..].eq_ignore_ascii_case(b"GMT")
    {
        return None;
    }
    let month = MONTHS
        .iter()
        .position(|name| name.eq_ignore_ascii_case(&value[8..11]))?;
    let year = digits(&value[12..16])?;
    let day = digits(&value[5..7])?;
    let hour = digits(&value[17..19])?;
    let minute = digits(&value[20..22])?;
    let second = digits(&value[23..25])?;
    if year == 0 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        28 + i64::from(leap),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=month_days[month]).contains(&day) {
        return None;
    }
    let days = days_before_year(year) - days_before_year(1970)
        + month_days[..month].iter().sum::<i64>()
        + day
        - 1;
    if !WEEKDAYS[days.rem_euclid(7) as usize].eq_ignore_ascii_case(&value[..3]) {
        return None;
    }
    let seconds = ((days * 24 + hour) * 60 + minute) * 60 + second;
    let offset = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 {
        UNIX_EPOCH.checked_sub(offset)
    } else {
        UNIX_EPOCH.checked_add(offset)
    }
}

fn digits(value: &[u8]) -> Option<i64> {
    std::str::from_utf8(value)
        .ok()
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))?
        .parse()
        .ok()
}

fn days_before_year(year: i64) -> i64 {
    let completed = year - 1;
    completed * 365 + completed / 4 - completed / 100 + completed / 400
}
