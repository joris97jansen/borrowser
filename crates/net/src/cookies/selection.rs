use std::{borrow::Cow, cmp::Reverse, time::SystemTime};

use addressing::{BrowserUrl, UrlHost};

use super::{Cookie, CookieJar, SameSite, domain_matches, path_matches};
use crate::{StorageKey, headers::MAX_VALUE_BYTES};

#[derive(Clone, Copy)]
pub(crate) enum SameSiteMode {
    SameSite,
    CrossSiteTopLevelGet,
    CrossSite,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CookieMatchDecision {
    Included,
    Excluded(CookieExclusion),
    RetiredSession,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CookieExclusion {
    Partition,
    Expired,
    Domain,
    Path,
    Secure,
    SameSite,
    HeaderLimit,
}

impl CookieJar {
    /// HTTP retrieval includes HttpOnly cookies. A future non-HTTP API needs
    /// its own retrieval context and must exclude them.
    pub(crate) fn request_header(
        &mut self,
        key: &StorageKey,
        target: &BrowserUrl,
        same_site: SameSiteMode,
        now: SystemTime,
        mut observe: impl FnMut(CookieMatchDecision),
    ) -> Option<Vec<u8>> {
        if self.retired {
            observe(CookieMatchDecision::RetiredSession);
            return None;
        }
        if self.cookies.is_empty() {
            return None;
        }
        let (host, is_domain) = match target.host()? {
            UrlHost::Domain(host) => (Cow::Borrowed(host), true),
            UrlHost::Ipv4(address) => (Cow::Owned(address.to_string()), false),
            UrlHost::Ipv6(address) => (Cow::Owned(address.to_string()), false),
            UrlHost::Opaque(_) => return None,
        };

        let mut selected = Vec::new();
        for cookie in &mut self.cookies {
            let domain_match = if cookie.host_only {
                cookie.domain == host
            } else {
                is_domain && domain_matches(&host, &cookie.domain)
            };
            let exclusion = if cookie.key.partition() != key.partition() {
                Some(CookieExclusion::Partition)
            } else if cookie.is_expired(now) {
                Some(CookieExclusion::Expired)
            } else if !domain_match {
                Some(CookieExclusion::Domain)
            } else if !path_matches(target.path(), &cookie.path) {
                Some(CookieExclusion::Path)
            } else if cookie.secure && target.scheme() != "https" {
                Some(CookieExclusion::Secure)
            } else if !same_site.allows(cookie) {
                Some(CookieExclusion::SameSite)
            } else {
                None
            };
            if let Some(reason) = exclusion {
                observe(CookieMatchDecision::Excluded(reason));
            } else {
                selected.push(cookie);
            }
        }
        selected.sort_by(|a, b| a.request_order().cmp(&b.request_order()));

        let mut header = Vec::new();
        for cookie in selected {
            let separator = if header.is_empty() {
                b"".as_slice()
            } else {
                b"; "
            };
            let pair_bytes = cookie.name.len() + 1 + cookie.value.len();
            if header.len() + separator.len() + pair_bytes > MAX_VALUE_BYTES {
                observe(CookieMatchDecision::Excluded(CookieExclusion::HeaderLimit));
                continue;
            }
            header.extend_from_slice(separator);
            header.extend_from_slice(cookie.name.as_bytes());
            header.push(b'=');
            header.extend_from_slice(cookie.value.as_bytes());
            cookie.last_accessed_at = now;
            observe(CookieMatchDecision::Included);
        }
        (!header.is_empty()).then_some(header)
    }
}

impl Cookie {
    fn request_order(&self) -> (Reverse<usize>, SystemTime, &str, &str, bool) {
        (
            Reverse(self.path.len()),
            self.created_at,
            &self.name,
            &self.domain,
            self.host_only,
        )
    }
}

impl SameSiteMode {
    fn allows(self, cookie: &Cookie) -> bool {
        matches!(
            (self, cookie.same_site),
            (Self::SameSite, _)
                | (_, SameSite::None)
                | (
                    Self::CrossSiteTopLevelGet,
                    SameSite::Lax | SameSite::Default
                )
        )
    }
}
