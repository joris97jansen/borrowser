use std::time::{Duration, SystemTime};

use super::{CacheTimes, http_date::parse_http_date};
use crate::{
    HttpHeaders,
    headers::{is_token_byte, split_header_value},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheField<T> {
    #[default]
    Absent,
    Invalid,
    Value(T),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheControl {
    pub max_age: CacheField<Duration>,
    pub no_store: bool,
    pub no_cache: bool,
    pub must_revalidate: bool,
    pub public: bool,
    pub private: bool,
}

impl CacheControl {
    /// Also report invalid directive syntax, which can hide restrictive
    /// directives inside a broken quoted string.
    pub(super) fn parse(headers: &HttpHeaders) -> (Self, bool) {
        let mut control = Self::default();
        let mut malformed = false;
        for member in headers.values("cache-control").flat_map(split_header_value) {
            if member.is_empty() {
                continue;
            }
            let mut parts = member.splitn(2, |&byte| byte == b'=');
            let name = parts.next().unwrap_or_default().trim_ascii_end();
            let argument = parts.next().map(<[u8]>::trim_ascii_start);
            malformed |= !is_token(name) || argument.is_some_and(|arg| !directive_argument(arg));
            if name.eq_ignore_ascii_case(b"max-age") {
                control.max_age = match (control.max_age, argument.and_then(delta_seconds_arg)) {
                    (CacheField::Absent, Some(age)) => CacheField::Value(age),
                    _ => CacheField::Invalid,
                };
            } else if name.eq_ignore_ascii_case(b"no-store") {
                control.no_store = true;
            } else if name.eq_ignore_ascii_case(b"no-cache") {
                control.no_cache = true;
            } else if name.eq_ignore_ascii_case(b"must-revalidate") {
                control.must_revalidate = true;
            } else if name.eq_ignore_ascii_case(b"public") {
                control.public = true;
            } else if name.eq_ignore_ascii_case(b"private") {
                control.private = true;
            }
        }
        (control, malformed)
    }
}

fn is_token(value: &[u8]) -> bool {
    !value.is_empty() && value.iter().copied().all(is_token_byte)
}

fn directive_argument(value: &[u8]) -> bool {
    let [b'"', quoted @ .., b'"'] = value else {
        return is_token(value);
    };
    let mut escaped = false;
    for &byte in quoted {
        if escaped {
            escaped = false;
        } else if byte == b'"' {
            return false;
        } else {
            escaped = byte == b'\\';
        }
    }
    !escaped
}

fn delta_seconds_arg(value: &[u8]) -> Option<Duration> {
    match value {
        [b'"', digits @ .., b'"'] => delta_seconds(digits),
        digits => delta_seconds(digits),
    }
}

fn delta_seconds(value: &[u8]) -> Option<Duration> {
    // RFC 9111 §1.2.2 permits this saturation limit for delta-seconds.
    const LIMIT: u64 = 1 << 31;
    if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let seconds = value.iter().fold(0u64, |seconds, &digit| {
        (seconds * 10 + u64::from(digit - b'0')).min(LIMIT)
    });
    Some(Duration::from_secs(seconds))
}

pub(super) fn singleton<T>(
    headers: &HttpHeaders,
    name: &str,
    parse: impl FnOnce(&[u8]) -> Option<T>,
) -> CacheField<T> {
    let mut values = headers.values(name);
    match (values.next(), values.next()) {
        (None, _) => CacheField::Absent,
        (Some(value), None) => {
            parse(value.trim_ascii()).map_or(CacheField::Invalid, CacheField::Value)
        }
        _ => CacheField::Invalid,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshnessMetadata {
    pub cache_control: CacheControl,
    pub date: CacheField<SystemTime>,
    pub expires: CacheField<SystemTime>,
    pub age: CacheField<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshnessLifetime {
    MaxAge(Duration),
    Expires(Duration),
    Unspecified,
    InvalidMaxAge,
    InvalidExpires,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaleReason {
    NoCache,
    InvalidDate,
    InvalidLifetime,
    NoExplicitLifetime,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshnessState {
    Fresh,
    Stale(StaleReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheFreshness {
    pub state: FreshnessState,
    pub lifetime: FreshnessLifetime,
    pub current_age: Duration,
    pub apparent_age: Duration,
    pub age_field: CacheField<Duration>,
    pub response_delay: Duration,
    pub resident_time: Duration,
}

impl FreshnessMetadata {
    pub(super) fn parse(headers: &HttpHeaders, cache_control: CacheControl) -> Self {
        let age = match headers
            .values("age")
            .next()
            .and_then(|value| value.split(|&byte| byte == b',').next())
        {
            Some(value) => {
                delta_seconds(value.trim_ascii()).map_or(CacheField::Invalid, CacheField::Value)
            }
            None => CacheField::Absent,
        };
        Self {
            cache_control,
            date: singleton(headers, "date", parse_http_date),
            expires: singleton(headers, "expires", parse_http_date),
            age,
        }
    }

    pub(super) fn evaluate(self, times: CacheTimes, now: SystemTime) -> CacheFreshness {
        use FreshnessLifetime::*;
        use FreshnessState::*;

        let response_time = times.response_time.unwrap_or(times.stored_at);
        let date = match self.date {
            CacheField::Value(date) => date,
            _ => response_time,
        };
        let apparent_age = elapsed(response_time, date);
        let age_value = match self.age {
            CacheField::Value(age) => age,
            _ => Duration::ZERO,
        };
        let response_delay = elapsed(response_time, times.request_time.unwrap_or(response_time));
        let resident_time = elapsed(now.max(times.stored_at), response_time);
        let current_age = apparent_age
            .max(age_value.saturating_add(response_delay))
            .saturating_add(resident_time);

        let lifetime = match (self.cache_control.max_age, self.expires) {
            (CacheField::Value(age), _) => MaxAge(age),
            (CacheField::Invalid, _) => InvalidMaxAge,
            (_, CacheField::Value(expires)) => Expires(elapsed(expires, date)),
            (_, CacheField::Invalid) => InvalidExpires,
            _ => Unspecified,
        };
        let state = if self.cache_control.no_cache {
            Stale(StaleReason::NoCache)
        } else if self.date == CacheField::Invalid {
            Stale(StaleReason::InvalidDate)
        } else {
            match lifetime {
                MaxAge(age) | Expires(age) if current_age < age => Fresh,
                MaxAge(_) | Expires(_) => Stale(StaleReason::Expired),
                Unspecified => Stale(StaleReason::NoExplicitLifetime),
                InvalidMaxAge | InvalidExpires => Stale(StaleReason::InvalidLifetime),
            }
        };
        CacheFreshness {
            state,
            lifetime,
            current_age,
            apparent_age,
            age_field: self.age,
            response_delay,
            resident_time,
        }
    }
}

fn elapsed(later: SystemTime, earlier: SystemTime) -> Duration {
    later.duration_since(earlier).unwrap_or_default()
}

pub(super) fn valid_etag(value: &[u8]) -> Option<()> {
    let quoted = value.strip_prefix(b"W/").unwrap_or(value);
    let [b'"', tag @ .., b'"'] = quoted else {
        return None;
    };
    tag.iter()
        .all(|&byte| matches!(byte, 0x21 | 0x23..=0x7e | 0x80..=0xff))
        .then_some(())
}
