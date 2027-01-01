//! Shared UTC calendar arithmetic for HTTP and cookie dates.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MONTHS: [&[u8]; 12] = [
    b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec",
];

pub(crate) fn month(value: &[u8]) -> Option<usize> {
    MONTHS
        .iter()
        .position(|name| name.eq_ignore_ascii_case(value))
}

pub(crate) fn digits(value: &[u8]) -> Option<i64> {
    std::str::from_utf8(value)
        .ok()
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))?
        .parse()
        .ok()
}

pub(crate) fn utc_day(year: i64, month: usize, day: i64) -> Option<i64> {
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
    if year == 0 || !(1..=*month_days.get(month)?).contains(&day) {
        return None;
    }
    Some(
        days_before_year(year) - days_before_year(1970)
            + month_days[..month].iter().sum::<i64>()
            + day
            - 1,
    )
}

pub(crate) fn utc_time(day: i64, hour: i64, minute: i64, second: i64) -> Option<SystemTime> {
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let seconds = ((day * 24 + hour) * 60 + minute) * 60 + second;
    let offset = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 {
        UNIX_EPOCH.checked_sub(offset)
    } else {
        UNIX_EPOCH.checked_add(offset)
    }
}

fn days_before_year(year: i64) -> i64 {
    let completed = year - 1;
    completed * 365 + completed / 4 - completed / 100 + completed / 400
}
