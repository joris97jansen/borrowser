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
    };
    let mut cache = HttpCache::default();
    assert!(matches!(cache.lookup(&target), CacheLookup::Miss));
    assert_eq!(
        cache.store(
            target.clone(),
            &HttpHeaders::new(),
            &completion,
            body,
            times
        ),
        CacheStorageDecision::Stored
    );

    let matching = scoped_key(&format!("{URL}#client-fragment"), TOP);
    let CacheLookup::Hit(entry) = cache.lookup(&matching) else {
        panic!("same partition and retrieval URL should hit");
    };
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
        assert!(matches!(cache.lookup(&other), CacheLookup::Miss));
    }
    session.reset();
    assert!(matches!(
        cache.lookup(&scoped_key(URL, TOP)),
        CacheLookup::Miss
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
    let CacheLookup::Hit(entry) = cache.lookup(&key) else {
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
    assert!(matches!(cache.lookup(&key), CacheLookup::Miss));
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
    let CacheLookup::Hit(entry) = cache.lookup(&key) else {
        panic!("entry at both limits should be stored");
    };
    assert_eq!(
        entry.size(),
        CacheEntrySize {
            body_bytes: MAX_CACHE_BODY_BYTES,
            entry_bytes: MAX_CACHE_ENTRY_BYTES,
        }
    );
}

#[test]
fn cache_decision_debug_snapshot_is_stable_and_content_redacted() {
    let key = key(&session(), URL, TOP);
    let mut cache = HttpCache::default();
    let empty = HttpHeaders::new();
    let body = b"body-secret";
    let request = fields(&[("authorization", b"auth-secret")]);
    let headers = fields(&[("etag", b"validator-secret")]);
    let terminal = done(response(200, headers, Some(URL.into())), body.len());
    let rejected = cache.store(key.clone(), &request, &terminal, body, times());
    let miss = format!("{:?}", cache.lookup(&key));
    let stored = cache.store(key.clone(), &empty, &terminal, body, times());
    let snapshot = format!(
        "key={key:?}\nstorage={rejected:?}\nlookup={miss}\nstorage={stored:?}\nlookup={:?}",
        cache.lookup(&key)
    );
    assert_eq!(
        snapshot,
        concat!(
            "key=HttpCacheKey { storage_key: StorageKey { partition: NetworkPartitionKey { ",
            "boundary: StorageBoundary { profile: StorageProfileId(7), session: \"<opaque>\", mode: Ephemeral }, ",
            "top_level_origin: Origin { kind: \"tuple\", scheme: \"https\", host_kind: \"domain\", port: None } }, ",
            "origin: Origin { kind: \"tuple\", scheme: \"https\", host_kind: \"domain\", port: None } }, ",
            "method: Get, request_url: ResourceIdentityKey { url: \"<redacted>\" }, key_bytes: 81 }\n",
            "storage=Rejected(Authorization)\nlookup=Miss\nstorage=Stored\n",
            "lookup=Hit(HttpCacheEntry { status: HttpStatus(200), size: CacheEntrySize { ",
            "body_bytes: 11, entry_bytes: 154 }, requires_revalidation: false, .. })",
        )
    );
}
