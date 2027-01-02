use super::*;
use crate::{
    BodyProgress, NetworkResponseInfo, StorageMode, StorageProfileId, StorageRequestContext,
    StorageSession,
};
use addressing::{ResourceAddress, ResourceKind};
use core_types::ResourceKind as Route;
use std::time::{Duration, UNIX_EPOCH};

const URL: &str = "https://private.test/path?query-secret";
const TOP: &str = "https://top-secret.test/";

fn url(input: &str) -> BrowserUrl {
    BrowserUrl::parse(input).unwrap().url
}

fn session() -> StorageSession {
    StorageSession::with_fixed_clock(StorageProfileId(7), StorageMode::Ephemeral, UNIX_EPOCH)
}

fn request(target: &str, top_level: &str) -> FetchRequest {
    FetchRequest::try_new(
        1,
        ResourceAddress::new(url(target), ResourceKind::Document),
        RequestMethod::Get,
        HttpHeaders::new(),
        None,
        Some(url(top_level).url_origin()),
    )
    .unwrap()
}

fn key(session: &StorageSession, target: &str, top_level: &str) -> HttpCacheKey {
    let request = request(target, top_level)
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument);
    HttpCacheKey::for_request(&request).unwrap()
}

fn times() -> CacheTimes {
    CacheTimes {
        stored_at: UNIX_EPOCH,
        response_time: None,
        request_time: None,
    }
}

fn fields(values: &[(&str, &[u8])]) -> HttpHeaders {
    let mut headers = HttpHeaders::new();
    for (name, value) in values {
        headers.append(name, value).unwrap();
    }
    headers
}

fn response(
    status: u16,
    headers: HttpHeaders,
    response_url: Option<String>,
) -> NetworkResponseInfo {
    NetworkResponseInfo::http(
        &ResourceAddress::new(url(URL), ResourceKind::Document),
        URL.into(),
        response_url,
        HttpStatus::try_from(status).unwrap(),
        headers,
    )
    .unwrap()
}

fn done(response: NetworkResponseInfo, bytes: usize) -> NetEvent {
    NetEvent::Done {
        request_id: 1,
        response,
        body: BodyProgress::try_new(Route::Html, bytes).unwrap(),
    }
}

#[test]
fn cache_key_uses_effective_url_and_requires_the_issued_storage_origin() {
    let session = session();
    let key = key(&session, URL, TOP);
    assert_eq!(key.method(), RequestMethod::Get);
    assert_eq!(key.request_url().as_str(), URL);
    let normalized = url("https://PRIVATE.test:443/path?query-secret#private-fragment");
    let storage_key = key.storage_key();
    assert_eq!(
        HttpCacheKey::new(storage_key.clone(), &normalized, "GET"),
        Ok(key.clone())
    );
    for method in ["POST", "HEAD", "get"] {
        assert_eq!(
            HttpCacheKey::new(storage_key.clone(), &normalized, method),
            Err(CacheKeyError::UnsupportedMethod)
        );
    }
    for input in ["file:///tmp/file", "https://user:pass@private.test/"] {
        assert_eq!(
            HttpCacheKey::new(storage_key.clone(), &url(input), "GET"),
            Err(CacheKeyError::UnsupportedUrl)
        );
    }
    assert_eq!(
        HttpCacheKey::new(storage_key.clone(), &url(TOP), "GET"),
        Err(CacheKeyError::StorageOriginMismatch)
    );
    assert_eq!(
        HttpCacheKey::for_request(&request(URL, TOP)),
        Err(CacheKeyError::MissingStorageKey)
    );
    let oversized_url = url(&format!("{URL}{}", "x".repeat(MAX_CACHE_ENTRY_BYTES)));
    assert_eq!(
        HttpCacheKey::new(storage_key.clone(), &oversized_url, "GET"),
        Err(CacheKeyError::KeyTooLarge)
    );

    let first = request(TOP, TOP)
        .with_storage_context(session.capture(), StorageRequestContext::TopLevelDocument);
    let redirected = first.for_redirect(normalized).unwrap();
    assert_eq!(HttpCacheKey::for_request(&redirected), Ok(key));
}

#[test]
fn stores_completed_get_with_response_metadata_and_matches_only_the_full_key() {
    let another_session = session();
    let session = session();
    let scoped_key = |target: &str, top_level: &str| key(&session, target, top_level);
    let target = scoped_key(URL, TOP);
    let headers = fields(&[
        ("Content-Type", b"text/html"),
        (
            "Cache-Control",
            b"max-age=120, extension=\"private, no-store, x\", no-cache=\"etag, expires\"",
        ),
        ("Date", b"Thu, 01 Jan 1970 00:00:00 GMT"),
        ("Age", b"5"),
        ("Expires", b"Thu, 01 Jan 1970 00:02:00 GMT"),
        ("ETag", b"W/\"secret-tag\""),
        ("Last-Modified", b"Wed, 31 Dec 1969 23:59:00 GMT"),
        ("Vary", b"Accept"),
        ("vary", b"Accept-Language"),
    ]);
    let body = b"private body";
    let response_url = format!("{URL}#response-fragment");
    let completion = done(
        response(200, headers.clone(), Some(response_url.clone())),
        body.len(),
    );
    let clock = session.capture();
    let times = CacheTimes {
        response_time: Some(clock.now()),
        stored_at: session.advance_clock(Duration::from_secs(2)).unwrap(),
        request_time: None,
    };
    let request_headers = HttpHeaders::new();
    let mut cache = HttpCache::default();
    assert!(matches!(
        cache.lookup(&target, &request_headers, clock.now()),
        CacheLookup::Miss(CacheMissReason::NoEntry)
    ));
    assert_eq!(
        cache.store(target.clone(), &request_headers, &completion, body, times),
        CacheStorageDecision::Stored
    );

    let matching = scoped_key(&format!("{URL}#client-fragment"), TOP);
    let CacheLookup::Hit {
        entry,
        freshness,
        vary_fields_matched,
    } = cache.lookup(&matching, &request_headers, clock.now())
    else {
        panic!("same partition and retrieval URL should hit");
    };
    assert_eq!(vary_fields_matched, 2);
    assert_eq!(freshness.current_age, Duration::from_secs(7));
    assert_eq!(freshness.state, FreshnessState::Stale(StaleReason::NoCache));
    assert_eq!(
        freshness.lifetime,
        FreshnessLifetime::MaxAge(Duration::from_secs(120))
    );
    assert_eq!(entry.key(), &target);
    assert_eq!(entry.status().code(), 200);
    assert_eq!(entry.body(), body);
    assert_eq!(entry.response_url().as_str(), response_url);
    assert_eq!(entry.headers(), &headers);
    assert_eq!(entry.times(), times);
    assert_eq!(entry.size().body_bytes, body.len());
    assert_eq!(
        entry.size().entry_bytes,
        body.len()
            + response_url.len()
            + URL.len()
            + "https://private.test".len()
            + "https://top-secret.test".len()
            + headers
                .iter()
                .map(|(n, v)| n.len() + v.len() + 4)
                .sum::<usize>()
    );
    assert!(entry.requires_revalidation());
    assert_eq!(entry.etag(), Some(b"W/\"secret-tag\"".as_slice()));
    assert_eq!(
        entry.last_modified(),
        Some((
            UNIX_EPOCH - Duration::from_secs(60),
            b"Wed, 31 Dec 1969 23:59:00 GMT".as_slice(),
        ))
    );
    assert_eq!(
        entry.etag_fields().collect::<Vec<_>>(),
        [b"W/\"secret-tag\""]
    );
    assert_eq!(
        entry.last_modified_fields().collect::<Vec<_>>(),
        [b"Wed, 31 Dec 1969 23:59:00 GMT"]
    );
    assert_eq!(
        entry.vary_fields().collect::<Vec<_>>(),
        [b"Accept".as_slice(), b"Accept-Language"]
    );

    for other in [
        scoped_key("https://private.test/path?other-query", TOP),
        scoped_key("https://private.test/other?query-secret", TOP),
        scoped_key(URL, "https://other-top.test/"),
        key(&another_session, URL, TOP),
    ] {
        assert!(matches!(
            cache.lookup(&other, &request_headers, clock.now()),
            CacheLookup::Miss(CacheMissReason::NoEntry)
        ));
    }
    session.reset();
    assert!(matches!(
        cache.lookup(&scoped_key(URL, TOP), &request_headers, clock.now()),
        CacheLookup::Miss(CacheMissReason::NoEntry)
    ));
}

#[test]
fn rejects_policy_and_status_failures_without_replacing_a_stored_entry() {
    use CacheStorageRejection::*;

    let key = key(&session(), URL, TOP);
    let empty = HttpHeaders::new();
    let mut cache = HttpCache::default();
    let initial = done(response(200, empty.clone(), Some(URL.into())), 4);
    assert_eq!(
        cache.store(key.clone(), &empty, &initial, b"keep", times()),
        CacheStorageDecision::Stored
    );

    for (request_fields, response_fields, status, reason) in [
        (
            empty.clone(),
            empty.clone(),
            206,
            UnsupportedStatus(Some(HttpStatus::try_from(206).unwrap())),
        ),
        (
            empty.clone(),
            empty.clone(),
            304,
            UnsupportedStatus(Some(HttpStatus::try_from(304).unwrap())),
        ),
        (
            fields(&[("authorization", b"secret")]),
            fields(&[("cache-control", b"public")]),
            200,
            Authorization,
        ),
        (
            fields(&[("cache-control", b"max-age=1, NO-STORE")]),
            empty.clone(),
            200,
            RequestNoStore,
        ),
        (
            empty.clone(),
            fields(&[
                ("cache-control", b"max-age=30"),
                ("Cache-Control", b"private, NO-STORE"),
            ]),
            200,
            ResponseNoStore,
        ),
        (
            empty.clone(),
            fields(&[("cache-control", b"Private = \"etag, expires\"")]),
            200,
            PrivateResponse,
        ),
        (
            empty.clone(),
            fields(&[("set-cookie", b"secret=value")]),
            200,
            SetCookie,
        ),
        (
            fields(&[("range", b"bytes=0-6")]),
            empty.clone(),
            200,
            PartialRepresentation,
        ),
        (
            empty.clone(),
            fields(&[("content-range", b"bytes 0-6/7")]),
            200,
            PartialRepresentation,
        ),
    ] {
        let terminal = done(response(status, response_fields, Some(URL.into())), 1);
        assert_eq!(
            cache.store(key.clone(), &request_fields, &terminal, b"x", times()),
            CacheStorageDecision::Rejected(reason)
        );
    }
    let CacheLookup::Hit { entry, .. } = cache.lookup(&key, &empty, UNIX_EPOCH) else {
        panic!("failed replacements must preserve the admitted entry");
    };
    assert_eq!(entry.body(), b"keep");
    assert!(!entry.requires_revalidation());
}

#[test]
fn rejects_incomplete_mismatched_and_unattributable_responses() {
    use CacheStorageRejection::*;

    let key = key(&session(), URL, TOP);
    let empty = HttpHeaders::new();
    let mut cache = HttpCache::default();
    let info = response(200, empty.clone(), Some(URL.into()));
    let start = NetEvent::Start {
        request_id: 1,
        response: info.clone(),
    };
    let failure = NetEvent::Error {
        request_id: 1,
        url: URL.into(),
        error_kind: crate::NetworkErrorKind::Cancelled,
        response: Some(info.clone()),
        body: Some(BodyProgress::try_new(Route::Html, 1).unwrap()),
        error: "cancelled".into(),
    };
    for (event, reason) in [
        (start, IncompleteResponse),
        (failure, IncompleteResponse),
        (done(info, 0), BodyLengthMismatch),
        (
            done(response(200, empty.clone(), None), 1),
            InvalidResponseUrl,
        ),
        (
            done(response(200, empty.clone(), Some("invalid".into())), 1),
            InvalidResponseUrl,
        ),
        (
            done(
                response(200, empty.clone(), Some("https://elsewhere.test/".into())),
                1,
            ),
            ResponseUrlMismatch,
        ),
    ] {
        assert_eq!(
            cache.store(key.clone(), &empty, &event, b"x", times()),
            CacheStorageDecision::Rejected(reason)
        );
    }
    assert!(matches!(
        cache.lookup(&key, &empty, UNIX_EPOCH),
        CacheLookup::Miss(CacheMissReason::NoEntry)
    ));
}

#[test]
fn body_and_total_entry_limits_are_independent_and_inclusive() {
    let key = key(&session(), URL, TOP);
    let empty = HttpHeaders::new();
    let mut cache = HttpCache::default();
    let target = format!("{URL}#");
    let fixed_bytes =
        URL.len() + "https://private.test".len() + "https://top-secret.test".len() + target.len();
    let padding = MAX_CACHE_ENTRY_BYTES - MAX_CACHE_BODY_BYTES - fixed_bytes;
    let mut body = vec![b'x'; MAX_CACHE_BODY_BYTES + 1];
    for (body_len, fragment_len, decision) in [
        (
            MAX_CACHE_BODY_BYTES + 1,
            0,
            CacheStorageDecision::Rejected(CacheStorageRejection::BodyTooLarge),
        ),
        (
            MAX_CACHE_BODY_BYTES,
            padding + 1,
            CacheStorageDecision::Rejected(CacheStorageRejection::EntryTooLarge),
        ),
        (MAX_CACHE_BODY_BYTES, padding, CacheStorageDecision::Stored),
    ] {
        body.truncate(body_len);
        let response_url = format!("{target}{}", "a".repeat(fragment_len));
        let terminal = done(response(200, empty.clone(), Some(response_url)), body_len);
        assert_eq!(
            cache.store(key.clone(), &empty, &terminal, &body, times()),
            decision
        );
    }
    let CacheLookup::Hit { entry, .. } = cache.lookup(&key, &empty, UNIX_EPOCH) else {
        panic!("entry at both limits should be stored");
    };
    assert_eq!(
        entry.size(),
        CacheEntrySize {
            body_bytes: MAX_CACHE_BODY_BYTES,
            entry_bytes: MAX_CACHE_ENTRY_BYTES,
        }
    );

    let response_headers = fields(&[("vary", b"Accept")]);
    let request_headers = fields(&[("accept", b"text/html")]);
    let target_at_limit = format!(
        "{target}{}",
        "a".repeat(padding - response_headers.byte_count())
    );
    let terminal = done(
        response(200, response_headers, Some(target_at_limit)),
        body.len(),
    );
    assert_eq!(
        cache.store(key.clone(), &request_headers, &terminal, &body, times()),
        CacheStorageDecision::Rejected(CacheStorageRejection::EntryTooLarge)
    );
    assert_eq!(
        cache.store(key, &empty, &terminal, &body, times()),
        CacheStorageDecision::Stored
    );
}

#[test]
fn cache_decision_debug_snapshot_is_stable_and_content_redacted() {
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let empty = HttpHeaders::new();
    let body = b"body-secret";
    let request = fields(&[("authorization", b"auth-secret")]);
    let headers = fields(&[
        ("etag", b"\"validator-secret\""),
        ("vary", b"Accept-Language"),
        ("cache-control", b"max-age=20"),
        ("age", b"4"),
    ]);
    let terminal = done(response(200, headers, Some(URL.into())), body.len());
    let rejected = cache.store(key.clone(), &request, &terminal, body, times());
    let miss = format!("{:?}", cache.lookup(&key, &empty, UNIX_EPOCH));
    let varied_request = fields(&[("accept-language", b"request-secret")]);
    let stored = cache.store(key.clone(), &varied_request, &terminal, body, times());
    let snapshot = format!(
        "key={key:?}\nstorage={rejected:?}\nlookup={miss}\nstorage={stored:?}\nlookup={:?}\nlookup={:?}",
        cache.lookup(&key, &empty, UNIX_EPOCH),
        cache.lookup(&key, &varied_request, UNIX_EPOCH + Duration::from_secs(16))
    );
    assert_eq!(
        snapshot,
        concat!(
            "key=HttpCacheKey { storage_key: StorageKey { partition: NetworkPartitionKey { ",
            "boundary: StorageBoundary { profile: StorageProfileId(7), session: \"<opaque>\", mode: Ephemeral }, ",
            "top_level_origin: Origin { kind: \"tuple\", scheme: \"https\", host_kind: \"domain\", port: None } }, ",
            "origin: Origin { kind: \"tuple\", scheme: \"https\", host_kind: \"domain\", port: None } }, ",
            "method: Get, request_url: ResourceIdentityKey { url: \"<redacted>\" }, key_bytes: 81 }\n",
            "storage=Rejected(Authorization)\nlookup=Miss(NoEntry)\nstorage=Stored\n",
            "lookup=Miss(VaryMismatch { field: \"accept-language\" })\n",
            "lookup=Hit { entry: HttpCacheEntry { status: HttpStatus(200), size: CacheEntrySize { ",
            "body_bytes: 11, entry_bytes: 247 }, requires_revalidation: false, .. }, ",
            "freshness: CacheFreshness { state: Stale(Expired), lifetime: MaxAge(20s), current_age: 20s, ",
            "apparent_age: 0ns, age_field: Value(4s), response_delay: 0ns, resident_time: 16s }, ",
            "vary_fields_matched: 1 }",
        )
    );
}

#[test]
fn max_age_uses_the_larger_initial_age_and_adds_residence_since_receipt() {
    let seconds = Duration::from_secs;
    let request_headers = HttpHeaders::new();
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let times = CacheTimes {
        request_time: Some(UNIX_EPOCH + seconds(1)),
        response_time: Some(UNIX_EPOCH + seconds(4)),
        stored_at: UNIX_EPOCH + seconds(5),
    };
    for (date, apparent_age, initial_age) in [
        (b"Thu, 01 Jan 1970 00:00:00 GMT".as_slice(), 4, 5),
        (b"Wed, 31 Dec 1969 23:59:58 GMT", 6, 6),
        (b"Thu, 01 Jan 1970 00:01:00 GMT", 0, 5),
    ] {
        let terminal = done(
            response(
                200,
                fields(&[
                    ("cache-control", b"MAX-age=\"10\", must-revalidate, public"),
                    ("expires", b"0"),
                    ("age", b"2, 200"),
                    ("age", b"999"),
                    ("date", date),
                ]),
                Some(URL.into()),
            ),
            0,
        );
        assert_eq!(
            cache.store(key.clone(), &request_headers, &terminal, b"", times),
            CacheStorageDecision::Stored
        );
        for (now, resident, expected) in [
            (0, 1, FreshnessState::Fresh),
            (13 - initial_age, 9 - initial_age, FreshnessState::Fresh),
            (
                14 - initial_age,
                10 - initial_age,
                FreshnessState::Stale(StaleReason::Expired),
            ),
        ] {
            let CacheLookup::Hit {
                entry, freshness, ..
            } = cache.lookup(&key, &request_headers, UNIX_EPOCH + seconds(now))
            else {
                panic!("expected matching cache entry");
            };
            let control = entry.freshness_metadata().cache_control;
            assert!(control.must_revalidate && control.public);
            assert_eq!(freshness.lifetime, FreshnessLifetime::MaxAge(seconds(10)));
            assert_eq!(freshness.apparent_age, seconds(apparent_age));
            assert_eq!(freshness.response_delay, seconds(3));
            assert_eq!(freshness.age_field, CacheField::Value(seconds(2)));
            assert_eq!(freshness.resident_time, seconds(resident));
            assert_eq!(freshness.current_age, seconds(initial_age + resident));
            assert_eq!(freshness.state, expected);
        }
    }
}

#[test]
fn expires_uses_origin_date_or_receipt_time_and_past_expiration_is_stale() {
    let seconds = Duration::from_secs;
    let request_headers = HttpHeaders::new();
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let times = CacheTimes {
        stored_at: UNIX_EPOCH + seconds(10),
        ..times()
    };
    for (headers, now, lifetime, state) in [
        (
            fields(&[("expires", b"thu, 01 jan 1970 00:00:20 gmt")]),
            19,
            10,
            FreshnessState::Fresh,
        ),
        (
            fields(&[("expires", b"Thu, 01 Jan 1970 00:00:20 GMT")]),
            20,
            10,
            FreshnessState::Stale(StaleReason::Expired),
        ),
        (
            fields(&[
                ("date", b"Wed, 31 Dec 1969 23:59:30 GMT"),
                ("expires", b"Thu, 01 Jan 1970 00:00:20 GMT"),
                ("age", b"-1"),
            ]),
            10,
            50,
            FreshnessState::Fresh,
        ),
        (
            fields(&[("expires", b"Wed, 31 Dec 1969 23:59:59 GMT")]),
            10,
            0,
            FreshnessState::Stale(StaleReason::Expired),
        ),
    ] {
        let terminal = done(response(200, headers, Some(URL.into())), 0);
        assert_eq!(
            cache.store(key.clone(), &request_headers, &terminal, b"", times),
            CacheStorageDecision::Stored
        );
        let CacheLookup::Hit { freshness, .. } =
            cache.lookup(&key, &request_headers, UNIX_EPOCH + seconds(now))
        else {
            panic!("expected matching cache entry");
        };
        assert_eq!(
            freshness.lifetime,
            FreshnessLifetime::Expires(seconds(lifetime))
        );
        assert_eq!(freshness.state, state);
    }
}

#[test]
fn invalid_freshness_metadata_does_not_create_fresh_entries() {
    use FreshnessLifetime::*;
    use StaleReason::*;

    let seconds = Duration::from_secs;
    let request_headers = HttpHeaders::new();
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    for (headers, lifetime, reason) in [
        (
            fields(&[
                ("cache-control", b"max-age=+10"),
                ("expires", b"Thu, 01 Jan 1970 00:00:20 GMT"),
            ]),
            InvalidMaxAge,
            InvalidLifetime,
        ),
        (
            fields(&[
                ("cache-control", b"max-age=30"),
                ("cache-control", b"max-age=30"),
            ]),
            InvalidMaxAge,
            InvalidLifetime,
        ),
        (
            fields(&[("expires", b"0")]),
            InvalidExpires,
            InvalidLifetime,
        ),
        (
            fields(&[
                ("expires", b"Thu, 01 Jan 1970 00:00:20 GMT"),
                ("expires", b"Thu, 01 Jan 1970 00:00:20 GMT"),
            ]),
            InvalidExpires,
            InvalidLifetime,
        ),
        (
            fields(&[
                ("date", b"Thu, 29 Feb 1900 00:00:00 GMT"),
                ("cache-control", b"max-age=30"),
            ]),
            MaxAge(seconds(30)),
            InvalidDate,
        ),
        (
            fields(&[
                ("date", b"Thu, 01 Jan 1970 00:00:00 GMT"),
                ("date", b"Thu, 01 Jan 1970 00:00:01 GMT"),
                ("cache-control", b"max-age=30"),
            ]),
            MaxAge(seconds(30)),
            InvalidDate,
        ),
        (
            fields(&[
                ("last-modified", b"Tue, 29 Feb 2000 00:00:00 GMT"),
                ("cache-control", b"immutable, stale-while-revalidate=30"),
            ]),
            Unspecified,
            NoExplicitLifetime,
        ),
    ] {
        let terminal = done(response(200, headers, Some(URL.into())), 0);
        assert_eq!(
            cache.store(key.clone(), &request_headers, &terminal, b"", times()),
            CacheStorageDecision::Stored
        );
        let CacheLookup::Hit { freshness, .. } = cache.lookup(&key, &request_headers, UNIX_EPOCH)
        else {
            panic!("expected matching cache entry");
        };
        assert_eq!(freshness.state, FreshnessState::Stale(reason));
        assert_eq!(freshness.lifetime, lifetime);
    }
}

#[test]
fn overflowing_age_saturates_and_malformed_validators_are_unavailable() {
    let request_headers = HttpHeaders::new();
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let headers = fields(&[
        ("cache-control", b"max-age=99999999999999999999999999999"),
        ("age", b"99999999999999999999999999999"),
        ("etag", b"\"a\""),
        ("etag", b"\"b\""),
        ("last-modified", b"Fri, 01 Jan 1970 00:00:00 GMT"),
    ]);
    let terminal = done(response(200, headers, Some(URL.into())), 0);
    assert_eq!(
        cache.store(key.clone(), &request_headers, &terminal, b"", times()),
        CacheStorageDecision::Stored
    );
    let CacheLookup::Hit {
        entry, freshness, ..
    } = cache.lookup(&key, &request_headers, UNIX_EPOCH)
    else {
        panic!("expected matching cache entry");
    };
    assert_eq!(freshness.current_age, Duration::from_secs(1 << 31));
    assert_eq!(freshness.state, FreshnessState::Stale(StaleReason::Expired));
    assert_eq!(entry.etag(), None);
    assert_eq!(entry.last_modified(), None);
}

#[test]
fn vary_selects_admitted_fields_in_occurrence_order_and_distinguishes_absence() {
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let request_headers = fields(&[
        ("Accept", b" text/html\t"),
        ("accept", b"text/plain"),
        ("x-irrelevant", b"a"),
    ]);
    let terminal = done(
        response(
            200,
            fields(&[("Vary", b" Accept,,"), ("vary", b"accept-Language, ACCEPT")]),
            Some(URL.into()),
        ),
        0,
    );
    assert_eq!(
        cache.store(key.clone(), &request_headers, &terminal, b"", times()),
        CacheStorageDecision::Stored
    );
    let matching = fields(&[
        ("accept", b"text/html"),
        ("ACCEPT", b"text/plain"),
        ("x-irrelevant", b"b"),
    ]);
    assert!(matches!(
        cache.lookup(&key, &matching, UNIX_EPOCH),
        CacheLookup::Hit {
            vary_fields_matched: 2,
            ..
        }
    ));
    for (headers, mismatch) in [
        (
            fields(&[("accept", b"text/plain"), ("accept", b"text/html")]),
            "accept",
        ),
        (fields(&[("accept", b"text/html, text/plain")]), "accept"),
        (
            fields(&[
                ("accept", b"text/html"),
                ("accept", b"text/plain"),
                ("accept-language", b""),
            ]),
            "accept-language",
        ),
        (fields(&[("accept", b"text/html")]), "accept"),
    ] {
        assert!(matches!(
            cache.lookup(&key, &headers, UNIX_EPOCH),
            CacheLookup::Miss(CacheMissReason::VaryMismatch { field }) if field == mismatch
        ));
    }
}

#[test]
fn unmatchable_vary_and_ambiguous_cache_control_are_rejected() {
    use CacheStorageRejection::*;

    let key = key(&session(), URL, TOP);
    let request_headers = HttpHeaders::new();
    let mut cache = HttpCache::default();
    for (headers, reason) in [
        (fields(&[("vary", b"Accept"), ("vary", b"*")]), VaryStar),
        (
            fields(&[("vary", b"accept-encoding")]),
            UnsupportedVaryField,
        ),
        (fields(&[("vary", b"Accept Language")]), MalformedVary),
        (
            fields(&[(
                "cache-control",
                b"max-age=30, extension=\"unterminated, no-store",
            )]),
            MalformedCacheControl,
        ),
    ] {
        let terminal = done(response(200, headers, Some(URL.into())), 0);
        assert_eq!(
            cache.store(key.clone(), &request_headers, &terminal, b"", times()),
            CacheStorageDecision::Rejected(reason)
        );
        assert!(matches!(
            cache.lookup(&key, &request_headers, UNIX_EPOCH),
            CacheLookup::Miss(CacheMissReason::NoEntry)
        ));
    }
}

fn store_quota_entry(
    cache: &mut HttpCache,
    key: &HttpCacheKey,
    payload: &[u8],
) -> CacheStorageDecision {
    cache.store(
        key.clone(),
        &HttpHeaders::new(),
        &done(
            response(
                200,
                HttpHeaders::new(),
                Some(key.request_url().as_str().to_owned()),
            ),
            payload.len(),
        ),
        payload,
        times(),
    )
}

fn cache_contains(cache: &HttpCache, key: &HttpCacheKey) -> bool {
    matches!(
        cache.lookup(key, &HttpHeaders::new(), UNIX_EPOCH),
        CacheLookup::Hit { .. }
    )
}

#[test]
fn at9_cache_count_evicts_in_admission_order_within_the_storage_key() {
    let session = session();
    let mut cache = HttpCache::default();
    let other = key(&session, URL, "https://another.test/");
    assert_eq!(
        store_quota_entry(&mut cache, &other, b"other"),
        CacheStorageDecision::Stored
    );
    let keys: Vec<_> = (0..=CACHE_KEY_QUOTA.max_entries)
        .map(|index| key(&session, &format!("{URL}&slot={index}"), TOP))
        .collect();
    for key in &keys[..CACHE_KEY_QUOTA.max_entries] {
        assert_eq!(
            store_quota_entry(&mut cache, key, b"old"),
            CacheStorageDecision::Stored
        );
    }
    assert_eq!(
        store_quota_entry(&mut cache, &keys[0], b"replacement"),
        CacheStorageDecision::Stored
    );
    assert!(cache_contains(&cache, &keys[1]));
    assert_eq!(
        store_quota_entry(&mut cache, keys.last().unwrap(), b"new"),
        CacheStorageDecision::Stored
    );
    assert!(cache_contains(&cache, &other));
    assert!(cache_contains(&cache, &keys[0]));
    assert!(!cache_contains(&cache, &keys[1]));
    assert_eq!(
        cache
            .storage_debug(Some(keys[0].storage_key()))
            .usage
            .entries,
        CACHE_KEY_QUOTA.max_entries
    );
    cache.retire();
    assert!(cache.entries.is_empty());
    assert_eq!(
        store_quota_entry(&mut cache, &keys[0], b"late"),
        CacheStorageDecision::Rejected(CacheStorageRejection::Retired)
    );
}

#[test]
fn at9_cache_byte_quotas_include_metadata_and_apply_across_storage_keys() {
    let session = session();
    let mut cache = HttpCache::default();
    let body = vec![b'x'; MAX_CACHE_BODY_BYTES];
    let first = key(&session, URL, TOP);
    let second = key(&session, &format!("{URL}&second"), TOP);
    assert_eq!(
        store_quota_entry(&mut cache, &first, &body),
        CacheStorageDecision::Stored
    );
    assert_eq!(
        store_quota_entry(&mut cache, &second, &body),
        CacheStorageDecision::Stored
    );
    assert!(!cache_contains(&cache, &first));
    let usage = cache.storage_debug(Some(second.storage_key())).usage;
    assert_eq!(usage.entries, 1);
    assert!(usage.bytes > body.len());

    let partitions: Vec<_> = (0..4)
        .map(|index| key(&session, URL, &format!("https://top{index}.test/")))
        .collect();
    for key in &partitions {
        assert_eq!(
            store_quota_entry(&mut cache, key, &body),
            CacheStorageDecision::Stored
        );
    }
    assert!(!cache_contains(&cache, &second));
    assert!(!cache_contains(&cache, &partitions[0]));
    assert!(
        partitions[1..]
            .iter()
            .all(|key| cache_contains(&cache, key))
    );
    let debug = cache.storage_debug(None);
    assert_eq!(debug.usage.entries, 3);
    assert!(debug.usage.bytes <= CACHE_PROFILE_QUOTA.max_bytes);
    assert_eq!(debug.quota_evictions, 3);
    assert_eq!(
        store_quota_entry(&mut cache, &first, &vec![b'x'; MAX_CACHE_BODY_BYTES + 1]),
        CacheStorageDecision::Rejected(CacheStorageRejection::BodyTooLarge)
    );
    assert_eq!(cache.storage_debug(None), debug);
}

#[test]
fn at9_cache_profile_entry_limit_applies_across_storage_keys() {
    let session = session();
    let mut cache = HttpCache::default();
    let keys: Vec<_> = (0..=CACHE_PROFILE_QUOTA.max_entries)
        .map(|index| key(&session, URL, &format!("https://top{index}.test/")))
        .collect();
    for key in &keys {
        assert_eq!(
            store_quota_entry(&mut cache, key, b"small"),
            CacheStorageDecision::Stored
        );
    }
    assert!(!cache_contains(&cache, &keys[0]));
    assert!(keys[1..].iter().all(|key| cache_contains(&cache, key)));
    assert_eq!(
        cache.storage_debug(None).usage.entries,
        CACHE_PROFILE_QUOTA.max_entries
    );
}
