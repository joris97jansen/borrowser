use super::*;
use crate::{NetworkPartitionKey, StorageContext, StorageMode, StorageProfileId, StorageSession};
use std::time::UNIX_EPOCH;

mod fetch;
mod selection;

const HOST: &str = "https://shop.example.com/account/view?q=private#fragment";
const NOW: SystemTime = UNIX_EPOCH;

fn url(raw: &str) -> BrowserUrl {
    BrowserUrl::parse(raw).unwrap().url
}

fn session() -> StorageSession {
    StorageSession::with_fixed_clock(StorageProfileId(1), StorageMode::Ephemeral, NOW)
}

fn key(context: &StorageContext, top: &BrowserUrl, source: &BrowserUrl) -> StorageKey {
    let partition = NetworkPartitionKey::new(context.boundary().clone(), top.url_origin()).unwrap();
    StorageKey::new(partition, source.url_origin()).unwrap()
}

fn receive(
    context: &StorageContext,
    top: &BrowserUrl,
    source: &BrowserUrl,
    fields: &[&[u8]],
) -> Vec<CookieDecision> {
    let mut result = Vec::new();
    let mut jar = context.cookie_jar().lock().unwrap();
    jar.store_response(
        &key(context, top, source),
        source,
        context.now(),
        fields.iter().copied(),
        |decision| result.push(decision),
    );
    result
}

#[test]
fn stores_typed_attributes_and_source_origin_with_redacted_debug() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let decisions = receive(&context, &source, &source, &[
        b"\tprivate_name = \"private_value\" ; DoMaIn=.EXAMPLE.COM; PaTH=/private-path; Secure=yes; HttpOnly; sAmEsItE=nOnE; ignored=x",
        b"empty=; Path=bad; SameSite=unknown; Expires=bad; Max-Age=+9; Domain=; Future-Attribute",
        b"strict=1; SameSite=Strict",
        b"lax=1; SameSite=Lax",
    ]);
    assert_eq!(decisions, [CookieDecision::Stored { replaced: false }; 4]);
    let jar = context.cookie_jar().lock().unwrap();
    let [typed, default, strict, lax] = jar.cookies.as_slice() else {
        panic!("expected four cookies")
    };
    assert_eq!(typed.name, "private_name");
    assert_eq!(typed.value, "\"private_value\"");
    assert_eq!(typed.domain, "example.com");
    assert!(!typed.host_only);
    assert_eq!(typed.path, "/private-path");
    assert_eq!(typed.created_at, NOW);
    assert_eq!(typed.last_accessed_at, NOW);
    assert_eq!(typed.lifetime, Lifetime::Session);
    assert!(typed.secure);
    assert!(typed.http_only);
    assert_eq!(typed.same_site, SameSite::None);
    assert_eq!(typed.key.origin().serialize(), "https://shop.example.com");
    assert_eq!(typed.key.partition().top_level_origin(), typed.key.origin());
    assert_eq!(default.value, "");
    assert_eq!(default.domain, "shop.example.com");
    assert!(default.host_only);
    assert_eq!(default.path, "/account");
    assert!(!default.secure);
    assert!(!default.http_only);
    assert_eq!(default.same_site, SameSite::Default);
    assert_eq!(default.lifetime, Lifetime::Session);
    assert_eq!(strict.same_site, SameSite::Strict);
    assert_eq!(lax.same_site, SameSite::Lax);
    let debug = format!("{typed:?} {decisions:?}");
    for secret in [
        "private_name",
        "private_value",
        "private-path",
        "example.com",
        "?q=",
        "fragment",
    ] {
        assert!(!debug.contains(secret));
    }
}

#[test]
fn rejects_invalid_pairs_domain_scopes_and_public_suffixes() {
    use CookieDecision::{ParseRejected, Rejected, Stored};
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    assert_eq!(
        receive(
            &context,
            &source,
            &source,
            &[
                b"absent-pair",
                b"=value",
                b"space name=1",
                b"bad/name=x",
                b"id=a b",
                b"id=\xff",
                b"id=\"unclosed",
                b"a=1, b=2",
                b"a=1; Domain=other.example",
                b"a=1; Domain=hop.example.com",
                b"a=1; Domain=example.com.",
                b"a=1; Domain=example..com",
                b"a=1; Domain=com",
            ]
        ),
        [
            ParseRejected(ParseRejection::MissingPair),
            ParseRejected(ParseRejection::InvalidName),
            ParseRejected(ParseRejection::InvalidName),
            ParseRejected(ParseRejection::InvalidName),
            ParseRejected(ParseRejection::InvalidValue),
            ParseRejected(ParseRejection::InvalidValue),
            ParseRejected(ParseRejection::InvalidValue),
            ParseRejected(ParseRejection::InvalidValue),
            Rejected(CookieRejection::DomainMismatch),
            Rejected(CookieRejection::DomainMismatch),
            Rejected(CookieRejection::InvalidDomain),
            Rejected(CookieRejection::InvalidDomain),
            Rejected(CookieRejection::PublicSuffix),
        ]
    );
    for host in ["https://site.co.uk/", "https://site.blogspot.com/"] {
        let host = url(host);
        let suffix = host
            .as_str()
            .trim_start_matches("https://site.")
            .trim_end_matches('/');
        let field = format!("id=1; Domain={suffix}");
        assert_eq!(
            receive(&context, &host, &host, &[field.as_bytes()]),
            [Rejected(CookieRejection::PublicSuffix)]
        );
    }
    let suffix = url("https://co.uk/");
    let ip = url("https://127.0.0.1/");
    let ipv6 = url("https://[::1]/");
    assert_eq!(
        receive(&context, &suffix, &suffix, &[b"id=1; Domain=co.uk"]),
        [Stored { replaced: false }]
    );
    assert_eq!(
        receive(&context, &ip, &ip, &[b"id=1; Domain=127.0.0.1", b"id=ok"]),
        [
            Rejected(CookieRejection::DomainMismatch),
            Stored { replaced: false }
        ]
    );
    assert_eq!(
        receive(&context, &ipv6, &ipv6, &[b"id=1; Domain=::1", b"id=ok"]),
        [
            Rejected(CookieRejection::DomainMismatch),
            Stored { replaced: false }
        ]
    );
    let jar = context.cookie_jar().lock().unwrap();
    assert!(jar.cookies.iter().all(|cookie| cookie.host_only));
    assert_eq!(jar.cookies[2].domain, "::1");
}

#[test]
fn cookie_dates_and_max_age_are_deterministic_with_a_lifetime_cap() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let decisions = receive(
        &context,
        &source,
        &source,
        &[
            b"expires=1; Expires=Thu, 01 Jan 1970 00:00:02 GMT",
            b"legacy=1; Expires=Thursday, 01-Jan-70 00:00:02 GMT",
            b"age=1; Max-Age=3; Expires=Wed, 31 Dec 1969 00:00:00 GMT; Max-Age=not-a-number",
            b"cap=1; Max-Age=9999999999999999999999999",
            b"datecap=1; Expires=Tue, 01 Jan 2030 00:00:00 GMT",
            b"session=1; Expires=Thu, 30 Feb 1970 00:00:00 GMT",
            b"old=1; Expires=Wed, 31 Dec 1969 23:59:59 GMT",
            b"zero=1; Max-Age=-1",
        ],
    );
    assert_eq!(
        &decisions[6..],
        [CookieDecision::Expired { removed: false }; 2]
    );
    let expires_in = |seconds| Lifetime::Persistent {
        expires_at: NOW + Duration::from_secs(seconds),
    };
    assert_eq!(
        context
            .cookie_jar()
            .lock()
            .unwrap()
            .cookies
            .iter()
            .map(|cookie| cookie.lifetime)
            .collect::<Vec<_>>(),
        [
            expires_in(2),
            expires_in(2),
            expires_in(3),
            expires_in(MAX_COOKIE_AGE_SECONDS),
            expires_in(MAX_COOKIE_AGE_SECONDS),
            Lifetime::Session
        ]
    );
    session.advance_clock(Duration::from_secs(2)).unwrap();
    assert_eq!(
        receive(&context, &source, &source, &[b"invalid"]),
        [
            CookieDecision::EvictedExpired { count: 2 },
            CookieDecision::ParseRejected(ParseRejection::MissingPair)
        ]
    );
    session.advance_clock(Duration::from_secs(1)).unwrap();
    assert_eq!(
        receive(&context, &source, &source, &[b"age=updated"]),
        [
            CookieDecision::EvictedExpired { count: 1 },
            CookieDecision::Stored { replaced: false }
        ]
    );
}

#[test]
fn ignores_oversized_attribute_values_before_resolving_duplicates() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let exact_age = "9".repeat(MAX_COOKIE_ATTRIBUTE_BYTES);
    let large_age = format!("{exact_age}9");
    let large_domain = "a".repeat(MAX_COOKIE_ATTRIBUTE_BYTES + 1);
    let large_path = format!("/{}", "p".repeat(MAX_COOKIE_ATTRIBUTE_BYTES));
    let exact = format!("exact=1; Max-Age={exact_age}");
    let duplicates = format!(
        "duplicates=1; Max-Age=60; Max-Age={large_age}; Domain=example.com; Domain={large_domain}; Path=/selected; Path={large_path}"
    );
    assert_eq!(
        receive(
            &context,
            &source,
            &source,
            &[exact.as_bytes(), duplicates.as_bytes()]
        ),
        [CookieDecision::Stored { replaced: false }; 2]
    );
    let jar = context.cookie_jar().lock().unwrap();
    assert_eq!(
        jar.cookies[0].lifetime,
        Lifetime::Persistent {
            expires_at: NOW + Duration::from_secs(MAX_COOKIE_AGE_SECONDS),
        }
    );
    let duplicates = &jar.cookies[1];
    assert_eq!(
        duplicates.lifetime,
        Lifetime::Persistent {
            expires_at: NOW + Duration::from_secs(60),
        }
    );
    assert_eq!(duplicates.domain, "example.com");
    assert_eq!(duplicates.path, "/selected");
}

#[test]
fn replacement_and_deletion_use_domain_host_only_path_and_partition() {
    let other_session = session();
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let partition = url("https://top.example.net/");
    let other_source = url("https://www.example.com/account/other");
    receive(
        &context,
        &source,
        &source,
        &[
            b"id=host",
            b"id=domain; Domain=shop.example.com",
            b"id=root; Path=/",
        ],
    );
    receive(
        &context,
        &partition,
        &source,
        &[b"id=partitioned; Domain=example.com"],
    );
    assert!(
        other_session
            .capture()
            .cookie_jar()
            .lock()
            .unwrap()
            .cookies
            .is_empty()
    );
    let later = session.advance_clock(Duration::from_secs(4)).unwrap();
    assert_eq!(
        receive(
            &context,
            &source,
            &source,
            &[b"id=new", b"id=; Domain=shop.example.com; Max-Age=0"]
        ),
        [
            CookieDecision::Stored { replaced: true },
            CookieDecision::Expired { removed: true }
        ]
    );
    assert_eq!(
        receive(
            &context,
            &partition,
            &other_source,
            &[b"id=shared; Domain=example.com"]
        ),
        [CookieDecision::Stored { replaced: true }]
    );
    let jar = context.cookie_jar().lock().unwrap();
    assert_eq!(
        jar.cookies
            .iter()
            .map(|cookie| cookie.value.as_str())
            .collect::<Vec<_>>(),
        ["root", "new", "shared"]
    );
    assert_eq!(jar.cookies[1].created_at, NOW);
    assert_eq!(jar.cookies[1].last_accessed_at, later);
    assert_eq!(jar.cookies[2].key.origin(), &other_source.url_origin());
}

#[test]
fn bounds_field_and_path_before_accepting_new_entries() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let at_limit = format!("id={}", "a".repeat(MAX_COOKIE_FIELD_BYTES - 3));
    let oversized = format!("{at_limit}a");
    let long_url = url(&format!(
        "https://example.com/{}/x",
        "p".repeat(MAX_COOKIE_ATTRIBUTE_BYTES)
    ));
    assert_eq!(
        receive(
            &context,
            &source,
            &source,
            &[at_limit.as_bytes(), oversized.as_bytes()]
        ),
        [
            CookieDecision::Stored { replaced: false },
            CookieDecision::ParseRejected(ParseRejection::FieldTooLarge)
        ]
    );
    assert_eq!(
        receive(
            &context,
            &long_url,
            &long_url,
            &[b"long=default", b"long=explicit; Path=/"]
        ),
        [
            CookieDecision::Rejected(CookieRejection::PathTooLarge),
            CookieDecision::Stored { replaced: false }
        ]
    );
}

#[test]
fn at9_cookie_domain_limit_sweeps_expired_then_evicts_least_recently_used() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let scope = key(&context, &source, &source);
    receive(
        &context,
        &source,
        &source,
        &[b"used=1; Path=/account", b"soon=1; Max-Age=2"],
    );
    for index in 0..COOKIE_DOMAIN_LIMIT - 2 {
        let field = format!("id{index}=1; Path=/elsewhere");
        assert_eq!(
            receive(&context, &source, &source, &[field.as_bytes()]),
            [CookieDecision::Stored { replaced: false }]
        );
    }
    session.advance_clock(Duration::from_secs(2)).unwrap();
    assert_eq!(
        context
            .cookie_jar()
            .lock()
            .unwrap()
            .request_header(
                &scope,
                &source,
                SameSiteMode::SameSite,
                context.now(),
                |_| {},
            )
            .as_deref(),
        Some(b"used=1".as_slice())
    );
    assert_eq!(
        receive(&context, &source, &source, &[b"new=1", b"over=1"]),
        [
            CookieDecision::EvictedExpired { count: 1 },
            CookieDecision::Stored { replaced: false },
            CookieDecision::EvictedForQuota { count: 1 },
            CookieDecision::Stored { replaced: false },
        ]
    );
    let jar = context.cookie_jar().lock().unwrap();
    assert_eq!(jar.cookies.len(), COOKIE_DOMAIN_LIMIT);
    assert!(jar.cookies.iter().any(|cookie| cookie.name == "used"));
    assert!(
        !jar.cookies
            .iter()
            .any(|cookie| matches!(cookie.name.as_str(), "id0" | "soon"))
    );
    assert_eq!(jar.storage_debug(Some(&scope)).quota_evictions, 1);
    assert_eq!(jar.expired_evictions(), 1);
}

#[test]
fn at9_cookie_storage_key_quota_applies_to_bytes_and_multiple_domains() {
    let session = session();
    let context = session.capture();
    let source = url("https://a.shop.example.com/");
    let scope = key(&context, &source, &source);
    let other = url("https://another.test/");
    receive(&context, &other, &other, &[b"other=1"]);
    for index in 0..=COOKIE_KEY_QUOTA.max_entries {
        let domain = ["a.shop.example.com", "shop.example.com", "example.com"][index % 3];
        let field = format!("small{index}=1; Domain={domain}");
        receive(&context, &source, &source, &[field.as_bytes()]);
    }
    {
        let jar = context.cookie_jar().lock().unwrap();
        assert_eq!(
            jar.storage_debug(Some(&scope)).usage.entries,
            COOKIE_KEY_QUOTA.max_entries
        );
        assert_eq!(jar.storage_debug(None).quota_evictions, 1);
        assert!(!jar.cookies.iter().any(|cookie| cookie.name == "small0"));
    }
    let payload = "a".repeat(4_000);
    for index in 0..20 {
        let field = format!("large{index}={payload}");
        receive(&context, &source, &source, &[field.as_bytes()]);
    }
    let jar = context.cookie_jar().lock().unwrap();
    let usage = jar.storage_debug(Some(&scope)).usage;
    assert_eq!(usage.entries, 15);
    assert!(usage.bytes > 15 * payload.len());
    assert!(usage.bytes <= COOKIE_KEY_QUOTA.max_bytes);
    assert!(jar.cookies.iter().any(|cookie| cookie.name == "other"));
    assert!(!jar.cookies.iter().any(|cookie| cookie.name == "large0"));
}

#[test]
fn at9_cookie_profile_quota_applies_across_storage_keys() {
    let session = session();
    let context = session.capture();
    let count = COOKIE_PROFILE_QUOTA.max_entries;
    for index in 0..=count {
        let source = url(&format!("https://cookie{index}.test/"));
        let field = format!("small{index}=1");
        receive(&context, &source, &source, &[field.as_bytes()]);
    }
    {
        let jar = context.cookie_jar().lock().unwrap();
        assert_eq!(jar.storage_debug(None).usage.entries, count);
        assert_eq!(jar.storage_debug(None).quota_evictions, 1);
        assert!(!jar.cookies.iter().any(|cookie| cookie.name == "small0"));
    }
    let payload = "a".repeat(4_000);
    for index in 0..140 {
        let source = url(&format!("https://large{index}.test/"));
        let field = format!("large{index}={payload}");
        receive(&context, &source, &source, &[field.as_bytes()]);
    }
    let jar = context.cookie_jar().lock().unwrap();
    let usage = jar.storage_debug(None).usage;
    assert!(usage.entries < 140);
    assert!(usage.bytes <= COOKIE_PROFILE_QUOTA.max_bytes);
    assert!(!jar.cookies.iter().any(|cookie| cookie.name == "large0"));
    assert!(jar.cookies.iter().any(|cookie| cookie.name == "large139"));
}

#[test]
fn enforces_secure_setting_prefixes_and_insecure_overlay() {
    let session = session();
    let context = session.capture();
    let source = url(HOST);
    let http = url("http://shop.example.com/account/view");
    assert_eq!(
        receive(
            &context,
            &source,
            &source,
            &[
                b"id=private; Secure",
                b"bad=1; SameSite=None",
                b"__secure-id=1",
                b"__Host-id=1; Secure",
                b"__Host-id=1; Secure; Path=/; Domain=shop.example.com",
                b"__Host-id=1; Secure; Path=/",
            ]
        ),
        [
            CookieDecision::Stored { replaced: false },
            CookieDecision::Rejected(CookieRejection::SameSiteNoneWithoutSecure),
            CookieDecision::Rejected(CookieRejection::InvalidPrefix),
            CookieDecision::Rejected(CookieRejection::InvalidPrefix),
            CookieDecision::Rejected(CookieRejection::InvalidPrefix),
            CookieDecision::Stored { replaced: false },
        ]
    );
    assert_eq!(
        receive(
            &context,
            &source,
            &http,
            &[
                b"x=1; Secure",
                b"id=; Max-Age=0",
                b"id=shadow; Path=/account/detail",
                b"id=separate; Path=/accountant",
            ]
        ),
        [
            CookieDecision::Rejected(CookieRejection::SecureOverHttp),
            CookieDecision::Rejected(CookieRejection::InsecureOverlay),
            CookieDecision::Rejected(CookieRejection::InsecureOverlay),
            CookieDecision::Stored { replaced: false },
        ]
    );
}
