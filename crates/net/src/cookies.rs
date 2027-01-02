//! Session-scoped storage and retrieval of HTTP cookies.

mod parse;
mod selection;
#[cfg(test)]
mod tests;

use crate::StorageKey;
use addressing::{BrowserUrl, UrlHost};
use parse::{ParseRejection, ParsedCookie};
pub(crate) use selection::SameSiteMode;
use std::{
    fmt,
    time::{Duration, SystemTime},
};

const MAX_COOKIE_FIELD_BYTES: usize = 4096;
const MAX_COOKIE_ATTRIBUTE_BYTES: usize = 1024;
const MAX_COOKIE_HOST_BYTES: usize = 254;
const MAX_COOKIES_PER_SESSION: usize = 256;
const MAX_COOKIE_AGE_SECONDS: u64 = 400 * 24 * 60 * 60;

#[derive(Default)]
pub(crate) struct CookieJar {
    cookies: Vec<Cookie>,
    retired: bool,
}

impl CookieJar {
    pub(crate) fn retire(&mut self) {
        self.cookies = Vec::new();
        self.retired = true;
    }

    /// Fetch has checked the response's eligibility and provenance. All fields
    /// in this response use the same time and are processed in wire order.
    pub(crate) fn store_response<'a>(
        &mut self,
        key: &StorageKey,
        source: &BrowserUrl,
        now: SystemTime,
        fields: impl Iterator<Item = &'a [u8]>,
        mut observe: impl FnMut(CookieDecision),
    ) {
        if self.retired {
            observe(CookieDecision::Rejected(CookieRejection::RetiredSession));
            return;
        }

        let before = self.cookies.len();
        self.cookies.retain(|cookie| !cookie.is_expired(now));
        let expired = before - self.cookies.len();
        if expired != 0 {
            observe(CookieDecision::EvictedExpired { count: expired });
        }

        for field in fields {
            let decision = match parse::set_cookie(field) {
                Err(reason) => CookieDecision::ParseRejected(reason),
                Ok(parsed) => match self.store(key, source, now, parsed) {
                    Ok(decision) => decision,
                    Err(reason) => CookieDecision::Rejected(reason),
                },
            };
            observe(decision);
        }
    }

    fn store(
        &mut self,
        key: &StorageKey,
        source: &BrowserUrl,
        now: SystemTime,
        parsed: ParsedCookie<'_>,
    ) -> Result<CookieDecision, CookieRejection> {
        let mut cookie = Cookie::from_response(key, source, now, parsed)?;
        if source.scheme() == "http"
            && self.cookies.iter().any(|existing| {
                existing.secure
                    && existing.key.partition() == cookie.key.partition()
                    && existing.name == cookie.name
                    && (domain_matches(&existing.domain, &cookie.domain)
                        || domain_matches(&cookie.domain, &existing.domain))
                    && path_matches(&cookie.path, &existing.path)
            })
        {
            return Err(CookieRejection::InsecureOverlay);
        }

        let existing = self
            .cookies
            .iter()
            .position(|existing| existing.same_identity(&cookie));
        if cookie.is_expired(now) {
            if let Some(index) = existing {
                self.cookies.remove(index);
            }
            return Ok(CookieDecision::Expired {
                removed: existing.is_some(),
            });
        }

        if existing.is_none() && self.cookies.len() >= MAX_COOKIES_PER_SESSION {
            return Err(CookieRejection::SessionLimit);
        }
        let decision = CookieDecision::Stored {
            replaced: existing.is_some(),
        };
        if let Some(index) = existing {
            cookie.created_at = self.cookies[index].created_at;
            self.cookies[index] = cookie;
        } else {
            self.cookies.push(cookie);
        }
        Ok(decision)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CookieDecision {
    ParseRejected(ParseRejection),
    Rejected(CookieRejection),
    Stored { replaced: bool },
    Expired { removed: bool },
    EvictedExpired { count: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CookieRejection {
    RetiredSession,
    HostOutOfScope,
    InvalidDomain,
    DomainMismatch,
    PublicSuffix,
    PathTooLarge,
    SecureOverHttp,
    SameSiteNoneWithoutSecure,
    InvalidPrefix,
    ExpirationOverflow,
    InsecureOverlay,
    SessionLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SameSite {
    Default,
    Lax,
    Strict,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lifetime {
    Session,
    Persistent { expires_at: SystemTime },
}

struct Cookie {
    name: String,
    value: String,
    domain: String,
    host_only: bool,
    path: String,
    created_at: SystemTime,
    last_accessed_at: SystemTime,
    lifetime: Lifetime,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
    // The partition scopes matching. The origin records the URL's scheme,
    // host, and effective port without retaining its path, query, or fragment.
    key: StorageKey,
}

impl Cookie {
    fn from_response(
        key: &StorageKey,
        source: &BrowserUrl,
        now: SystemTime,
        parsed: ParsedCookie<'_>,
    ) -> Result<Self, CookieRejection> {
        let (domain, host_only) = cookie_domain(source.host(), parsed.domain)?;
        let path = parsed.path.unwrap_or_else(|| default_path(source.path()));
        if path.len() > MAX_COOKIE_ATTRIBUTE_BYTES {
            return Err(CookieRejection::PathTooLarge);
        }
        if parsed.secure && source.scheme() != "https" {
            return Err(CookieRejection::SecureOverHttp);
        }
        if parsed.same_site == SameSite::None && !parsed.secure {
            return Err(CookieRejection::SameSiteNoneWithoutSecure);
        }
        if (has_prefix(parsed.name, "__Secure-") && !parsed.secure)
            || (has_prefix(parsed.name, "__Host-")
                && !(parsed.secure
                    && host_only
                    && parsed.domain.is_none()
                    && parsed.path == Some("/")))
        {
            return Err(CookieRejection::InvalidPrefix);
        }

        let expires_at = if let Some(seconds) = parsed.max_age {
            Some(
                now.checked_add(Duration::from_secs(seconds))
                    .ok_or(CookieRejection::ExpirationOverflow)?,
            )
        } else {
            let limit = now.checked_add(Duration::from_secs(MAX_COOKIE_AGE_SECONDS));
            parsed
                .expires
                .map(|expires| limit.map_or(expires, |limit| expires.min(limit)))
        };
        Ok(Self {
            name: parsed.name.to_owned(),
            value: parsed.value.to_owned(),
            domain,
            host_only,
            path: path.to_owned(),
            created_at: now,
            last_accessed_at: now,
            lifetime: expires_at.map_or(Lifetime::Session, |expires_at| Lifetime::Persistent {
                expires_at,
            }),
            secure: parsed.secure,
            http_only: parsed.http_only,
            same_site: parsed.same_site,
            key: key.clone(),
        })
    }

    fn same_identity(&self, other: &Self) -> bool {
        self.key.partition() == other.key.partition()
            && self.name == other.name
            && self.domain == other.domain
            && self.host_only == other.host_only
            && self.path == other.path
    }

    fn is_expired(&self, now: SystemTime) -> bool {
        matches!(self.lifetime, Lifetime::Persistent { expires_at } if expires_at <= now)
    }
}

impl fmt::Debug for Cookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cookie")
            .field("pair_bytes", &(self.name.len() + self.value.len() + 1))
            .field("host_only", &self.host_only)
            .field("created_at", &self.created_at)
            .field("last_accessed_at", &self.last_accessed_at)
            .field("lifetime", &self.lifetime)
            .field("secure", &self.secure)
            .field("http_only", &self.http_only)
            .field("same_site", &self.same_site)
            .finish_non_exhaustive()
    }
}

fn cookie_domain(
    host: Option<UrlHost<'_>>,
    attribute: Option<&[u8]>,
) -> Result<(String, bool), CookieRejection> {
    let host = match host {
        Some(UrlHost::Domain(host)) if host.len() <= MAX_COOKIE_HOST_BYTES => host,
        Some(UrlHost::Ipv4(address)) if attribute.is_none() => {
            return Ok((address.to_string(), true));
        }
        Some(UrlHost::Ipv6(address)) if attribute.is_none() => {
            return Ok((address.to_string(), true));
        }
        Some(UrlHost::Ipv4(_) | UrlHost::Ipv6(_)) => return Err(CookieRejection::DomainMismatch),
        _ => return Err(CookieRejection::HostOutOfScope),
    };
    let Some(domain) = attribute else {
        return Ok((host.to_owned(), true));
    };
    let domain = domain.strip_prefix(b".").unwrap_or(domain);
    if domain.len() >= MAX_COOKIE_HOST_BYTES
        || !domain.split(|&byte| byte == b'.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label[0].is_ascii_alphanumeric()
                && label[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        })
    {
        return Err(CookieRejection::InvalidDomain);
    }
    let domain = str::from_utf8(domain)
        .expect("ASCII cookie domain")
        .to_ascii_lowercase();
    if !domain_matches(host, &domain) {
        return Err(CookieRejection::DomainMismatch);
    }
    if psl::domain(domain.as_bytes()).is_none() {
        return if host == domain {
            Ok((domain, true))
        } else {
            Err(CookieRejection::PublicSuffix)
        };
    }
    Ok((domain, false))
}

fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn path_matches(request: &str, cookie: &str) -> bool {
    request
        .strip_prefix(cookie)
        .is_some_and(|suffix| suffix.is_empty() || cookie.ends_with('/') || suffix.starts_with('/'))
}

fn default_path(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((parent, _)) if parent.starts_with('/') => parent,
        _ => "/",
    }
}

fn has_prefix(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|name| name.eq_ignore_ascii_case(prefix))
}
