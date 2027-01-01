use crate::date::{digits, month, utc_day, utc_time};
use std::time::SystemTime;

const WEEKDAYS: [&[u8]; 7] = [b"Thu", b"Fri", b"Sat", b"Sun", b"Mon", b"Tue", b"Wed"];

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
    let month = month(&value[8..11])?;
    let year = digits(&value[12..16])?;
    let day = digits(&value[5..7])?;
    let hour = digits(&value[17..19])?;
    let minute = digits(&value[20..22])?;
    let second = digits(&value[23..25])?;
    let days = utc_day(year, month, day)?;
    if !WEEKDAYS[days.rem_euclid(7) as usize].eq_ignore_ascii_case(&value[..3]) {
        return None;
    }
    utc_time(days, hour, minute, second)
}
