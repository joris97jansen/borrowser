use super::{MAX_COOKIE_AGE_SECONDS, MAX_COOKIE_ATTRIBUTE_BYTES, MAX_COOKIE_FIELD_BYTES, SameSite};
use crate::{date, headers::is_token_byte};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParseRejection {
    FieldTooLarge,
    MissingPair,
    InvalidName,
    InvalidValue,
}

pub(super) struct ParsedCookie<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub domain: Option<&'a [u8]>,
    pub path: Option<&'a str>,
    pub expires: Option<SystemTime>,
    pub max_age: Option<u64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
}

pub(super) fn set_cookie(field: &[u8]) -> Result<ParsedCookie<'_>, ParseRejection> {
    if field.len() > MAX_COOKIE_FIELD_BYTES {
        return Err(ParseRejection::FieldTooLarge);
    }
    let mut parts = field.split(|&byte| byte == b';');
    let (name, Some(value)) = split_pair(parts.next().unwrap_or_default()) else {
        return Err(ParseRejection::MissingPair);
    };
    if name.is_empty() || !name.iter().copied().all(is_token_byte) {
        return Err(ParseRejection::InvalidName);
    }
    let inner_value = value
        .strip_prefix(b"\"")
        .and_then(|value| value.strip_suffix(b"\""))
        .unwrap_or(value);
    if !inner_value
        .iter()
        .all(|byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e))
    {
        return Err(ParseRejection::InvalidValue);
    }
    let mut cookie = ParsedCookie {
        name: str::from_utf8(name).expect("ASCII cookie name"),
        value: str::from_utf8(value).expect("ASCII cookie value"),
        domain: None,
        path: None,
        expires: None,
        max_age: None,
        secure: false,
        http_only: false,
        same_site: SameSite::Default,
    };

    for attribute in parts {
        let (name, value) = split_pair(attribute);
        let value = value.unwrap_or_default();
        if value.len() > MAX_COOKIE_ATTRIBUTE_BYTES {
            continue;
        }
        if name.eq_ignore_ascii_case(b"expires") {
            if let Some(expires) = cookie_date(value) {
                cookie.expires = Some(expires);
            }
        } else if name.eq_ignore_ascii_case(b"max-age") {
            if let Some(max_age) = max_age(value) {
                cookie.max_age = Some(max_age);
            }
        } else if name.eq_ignore_ascii_case(b"domain") && !value.is_empty() {
            cookie.domain = Some(value);
        } else if name.eq_ignore_ascii_case(b"path") {
            cookie.path = str::from_utf8(value).ok().filter(|value| {
                value.starts_with('/') && value.bytes().all(|byte| matches!(byte, b' '..=b'~'))
            });
        } else if name.eq_ignore_ascii_case(b"secure") {
            cookie.secure = true;
        } else if name.eq_ignore_ascii_case(b"httponly") {
            cookie.http_only = true;
        } else if name.eq_ignore_ascii_case(b"samesite") {
            cookie.same_site = if value.eq_ignore_ascii_case(b"lax") {
                SameSite::Lax
            } else if value.eq_ignore_ascii_case(b"strict") {
                SameSite::Strict
            } else if value.eq_ignore_ascii_case(b"none") {
                SameSite::None
            } else {
                SameSite::Default
            };
        }
    }
    Ok(cookie)
}

fn split_pair(input: &[u8]) -> (&[u8], Option<&[u8]>) {
    let mut parts = input.splitn(2, |&byte| byte == b'=');
    (
        trim_ows(parts.next().unwrap_or_default()),
        parts.next().map(trim_ows),
    )
}

fn trim_ows(mut value: &[u8]) -> &[u8] {
    while let [b' ' | b'\t', rest @ ..] = value {
        value = rest;
    }
    while let [rest @ .., b' ' | b'\t'] = value {
        value = rest;
    }
    value
}

fn max_age(value: &[u8]) -> Option<u64> {
    let digits = value.strip_prefix(b"-").unwrap_or(value);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if digits.len() != value.len() {
        return Some(0);
    }
    // Clamp once the limit is reached, keeping arithmetic bounded for any
    // otherwise valid decimal in an admitted field.
    Some(digits.iter().fold(0, |seconds, digit| {
        (seconds * 10 + u64::from(digit - b'0')).min(MAX_COOKIE_AGE_SECONDS)
    }))
}

/// RFC 6265 §5.1.1 uses date tokens and two-digit years independently of
/// HTTP cache dates. Weekday and timezone tokens do not set the UTC date.
fn cookie_date(value: &[u8]) -> Option<SystemTime> {
    let mut time = None;
    let mut day = None;
    let mut month = None;
    let mut year = None;
    for token in value
        .split(|byte| matches!(byte, 0x09 | 0x20..=0x2f | 0x3b..=0x40 | 0x5b..=0x60 | 0x7b..=0x7e))
    {
        if time.is_none()
            && let Some(parsed) = time_token(token)
        {
            time = Some(parsed);
        } else if day.is_none()
            && let Some(parsed) = number_token(token, 1, 2)
        {
            day = Some(parsed);
        } else if month.is_none()
            && let Some(parsed) = token.get(..3).and_then(date::month)
        {
            month = Some(parsed);
        } else if year.is_none()
            && let Some(parsed) = number_token(token, 2, 4)
        {
            year = Some(parsed);
        }
    }
    let year = match year? {
        year @ 0..=69 => 2000 + year,
        year @ 70..=99 => 1900 + year,
        year @ 1601.. => year,
        _ => return None,
    };
    let (hour, minute, second) = time?;
    date::utc_time(date::utc_day(year, month?, day?)?, hour, minute, second)
}

fn number_token(token: &[u8], min: usize, max: usize) -> Option<i64> {
    let count = token
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if !(min..=max).contains(&count) {
        return None;
    }
    date::digits(&token[..count])
}

fn time_token(token: &[u8]) -> Option<(i64, i64, i64)> {
    let mut fields = token.splitn(3, |&byte| byte == b':');
    let hour = fields.next()?;
    let minute = fields.next()?;
    let second = fields.next()?;
    if hour.len() > 2 || minute.len() > 2 {
        return None;
    }
    Some((
        date::digits(hour)?,
        date::digits(minute)?,
        number_token(second, 1, 2)?,
    ))
}
