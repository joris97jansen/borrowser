use super::*;
use crate::{CacheMode, NetworkStorageSelection, StorageUsage};

const FRESH: (&str, &str) = ("cache-control", "max-age=60");
const TOP: &str = "https://top.example/";

fn run_session(request: &FetchRequest, steps: impl Into<VecDeque<Step>>) -> Vec<NetEvent> {
    collect(|cancel, callback| {
        fetch_http(
            request.clone(),
            ResourceKind::Html,
            Script(Mutex::new(steps.into())),
            cancel,
            callback,
            None,
        )
        .unwrap();
    })
}

fn step(f: impl FnOnce(&FetchRequest) -> FakeNetwork + Send + 'static) -> Step {
    Box::new(f)
}

#[test]
fn at6_default_replays_fresh_then_revalidates_stale() {
    let session = session();
    let issued = request(&session, URL, TOP);
    let events = run_session(
        &issued,
        [step(|attempt| {
            assert_eq!(attempt.headers().values("cache-control").count(), 0);
            let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gzip.write_all(OLD).unwrap();
            reply(
                attempt,
                200,
                &[
                    FRESH,
                    ("age", "10"),
                    ("etag", ETAG),
                    ("content-encoding", "gzip"),
                ],
                &gzip.finish().unwrap(),
            )
        })],
    );
    assert!(!success(&events, OLD).was_cached());

    session.advance_clock(Duration::from_secs(5)).unwrap();
    let same_resource = request(&session, "https://fixture.invalid/data?q=cache#new", TOP);
    let events = run_session(&same_resource, []);
    let response = success(&events, OLD);
    assert!(response.was_cached());
    assert!(!response.was_revalidated());
    assert_eq!(
        response.requested_url(),
        same_resource.original_url().as_str()
    );
    assert_eq!(
        response.reported_response_url(),
        Some(same_resource.current_url().as_str())
    );
    assert_eq!(
        response.headers().values("age").collect::<Vec<_>>(),
        [b"15"]
    );

    session.advance_clock(Duration::from_secs(45)).unwrap();
    let events = run_session(
        &same_resource,
        [step(|attempt| {
            validators(attempt, Some(ETAG), None);
            reply(attempt, 304, &[FRESH, ("etag", ETAG)], b"")
        })],
    );
    assert!(success(&events, OLD).was_revalidated());
    assert!(success(&run_session(&issued, []), OLD).was_cached());
}

#[test]
fn at6_no_store_ignores_existing_and_new_entries_reload_replaces() {
    let session = session();
    let issued = request(&session, URL, TOP);
    let events = run_session(
        &issued,
        [step(|r| reply(r, 200, &[FRESH, ("etag", ETAG)], OLD))],
    );
    assert!(!success(&events, OLD).was_cached());

    for mode in [CacheMode::NoStore, CacheMode::Reload] {
        let events = run_session(
            &issued.clone().with_cache_mode(mode),
            [step(|attempt| {
                validators(attempt, None, None);
                assert_eq!(
                    attempt.headers().values("cache-control").next(),
                    Some(b"no-cache".as_slice())
                );
                assert_eq!(
                    attempt.headers().values("pragma").next(),
                    Some(b"no-cache".as_slice())
                );
                reply(attempt, 200, &[FRESH], NEW)
            })],
        );
        assert!(!success(&events, NEW).was_cached());
        let expected = if mode == CacheMode::NoStore { OLD } else { NEW };
        assert!(success(&run_session(&issued, []), expected).was_cached());
    }

    let absent = request(&session, "https://fixture.invalid/absent", TOP);
    let events = run_session(
        &absent.clone().with_cache_mode(CacheMode::NoStore),
        [step(|r| reply(r, 200, &[FRESH], OLD))],
    );
    assert!(!success(&events, OLD).was_cached());
    let events = run_session(&absent, [step(|r| reply(r, 200, &[FRESH], NEW))]);
    assert!(!success(&events, NEW).was_cached());
}

#[test]
fn at6_no_cache_validates_fresh_entries_and_force_cache_respects_response_directives() {
    let session = session();
    let issued = request(&session, URL, TOP);
    let events = run_session(
        &issued,
        [step(|r| reply(r, 200, &[FRESH, ("etag", ETAG)], OLD))],
    );
    success(&events, OLD);
    let events = run_session(
        &issued.clone().with_cache_mode(CacheMode::NoCache),
        [step(|r| {
            validators(r, Some(ETAG), None);
            assert_eq!(
                r.headers().values("cache-control").next(),
                Some(b"max-age=0".as_slice())
            );
            reply(r, 304, &[FRESH, ("etag", ETAG)], b"")
        })],
    );
    assert!(success(&events, OLD).was_revalidated());

    session.advance_clock(Duration::from_secs(60)).unwrap();
    let force = issued.clone().with_cache_mode(CacheMode::ForceCache);
    assert!(success(&run_session(&force, []), OLD).was_cached());
    for directives in ["max-age=0, must-revalidate", "no-cache"] {
        let events = run_session(
            &issued.clone().with_cache_mode(CacheMode::Reload),
            [step(move |r| {
                reply(
                    r,
                    200,
                    &[("cache-control", directives), ("etag", ETAG)],
                    OLD,
                )
            })],
        );
        success(&events, OLD);
        let events = run_session(
            &force,
            [step(|r| {
                validators(r, Some(ETAG), None);
                reply(r, 304, &[FRESH, ("etag", ETAG)], b"")
            })],
        );
        assert!(success(&events, OLD).was_revalidated());
    }
}

#[test]
fn at6_redirect_hits_only_the_effective_target_in_its_partition() {
    let session = session();
    let start = request(&session, "https://start.invalid/redirect", TOP);
    let target = request(&session, URL, TOP);
    let events = run_session(
        &start,
        [
            step(|r| reply(r, 302, &[("location", URL)], b"")),
            step(|r| {
                assert_eq!(r.current_url().as_str(), URL);
                reply(r, 200, &[FRESH], OLD)
            }),
        ],
    );
    assert!(!success(&events, OLD).was_cached());
    assert!(success(&run_session(&target, []), OLD).was_cached());

    let events = run_session(&start, [step(|r| reply(r, 302, &[("location", URL)], b""))]);
    let response = success(&events, OLD);
    assert_eq!(response.redirect_chain().len(), 1);
    assert!(response.was_cached());

    let other_partition = request(&session, URL, "https://other.example/");
    let events = run_session(&other_partition, [step(|r| reply(r, 200, &[FRESH], NEW))]);
    assert!(!success(&events, NEW).was_cached());
    assert!(success(&run_session(&target, []), OLD).was_cached());
}

#[test]
fn at6_reset_retires_entries_and_late_network_writes() {
    let session = session();
    let issued = request(&session, URL, TOP);
    let old_generation = session.clone();
    let events = run_session(
        &issued,
        [step(move |r| {
            old_generation.reset();
            reply(r, 200, &[FRESH], OLD)
        })],
    );
    assert!(!success(&events, OLD).was_cached());

    let retired = issued.storage_context().unwrap();
    assert!(matches!(
        retired.http_cache().lock().unwrap().lookup(
            &HttpCacheKey::for_request(&issued).unwrap(),
            issued.headers(),
            retired.now()
        ),
        CacheLookup::Miss(CacheMissReason::NoEntry)
    ));

    let fresh = request(&session, URL, TOP);
    let events = run_session(&fresh, [step(|r| reply(r, 200, &[FRESH], NEW))]);
    assert!(!success(&events, NEW).was_cached());
    assert!(success(&run_session(&fresh, []), NEW).was_cached());
    session.reset();
    let events = run_session(&fresh, [step(|r| reply(r, 200, &[FRESH], OLD))]);
    assert!(!success(&events, OLD).was_cached());
}

#[test]
fn at9_cache_revalidation_accounts_for_growing_metadata() {
    let session = session();
    let first = request(&session, URL, TOP);
    let second = request(&session, "https://fixture.invalid/second", TOP);
    let body = vec![b'x'; MAX_CACHE_BODY_BYTES - 2048];
    for issued in [&first, &second] {
        let payload = body.clone();
        success(
            &run_session(
                issued,
                [step(move |r| {
                    reply(r, 200, &[FRESH, ("etag", ETAG)], &payload)
                })],
            ),
            &body,
        );
    }
    let before = session.network_storage_debug_snapshot(None);
    assert_eq!(before.cache.usage.entries, 2);

    let events = run_session(
        &second.clone().with_cache_mode(CacheMode::NoCache),
        [step(|r| {
            validators(r, Some(ETAG), None);
            let location = format!("/{}", "x".repeat(4096));
            reply(
                r,
                304,
                &[FRESH, ("etag", ETAG), ("content-location", &location)],
                b"",
            )
        })],
    );
    assert!(success(&events, &body).was_revalidated());
    let after = session.network_storage_debug_snapshot(None);
    assert_eq!(after.cache.usage.entries, 1);
    assert_eq!(after.cache.quota_evictions, 1);
    assert!(after.cache.usage.bytes <= after.cache_storage_key_quota.max_bytes);
    assert!(success(&run_session(&second, []), &body).was_cached());
    assert!(
        !success(
            &run_session(&first, [step(|r| reply(r, 200, &[], NEW))]),
            NEW
        )
        .was_cached()
    );
}

fn storage_requests(session: &StorageSession, origin: &str) -> (FetchRequest, FetchRequest) {
    (
        request(session, &format!("{origin}cache?private-query"), origin),
        request(session, &format!("{origin}cookies"), origin).with_cache_mode(CacheMode::NoStore),
    )
}

fn populate_network_storage(cache: &FetchRequest, cookies: &FetchRequest) {
    success(
        &run_session(cache, [step(|r| reply(r, 200, &[FRESH], OLD))]),
        OLD,
    );
    success(
        &run_session(
            cookies,
            [step(|r| {
                reply(
                    r,
                    200,
                    &[(
                        "set-cookie",
                        "secret=private-value; Path=/cookies; Max-Age=30",
                    )],
                    b"",
                )
            })],
        ),
        b"",
    );
}

#[test]
fn at9_clearing_is_scoped_by_key_and_store_selection() {
    use NetworkStorageSelection::{All, Cache, Cookies};
    const A: &str = "https://private-a.test/";
    const B: &str = "https://private-b.test/";

    for (selection, scoped) in [(All, false), (All, true), (Cache, false), (Cookies, false)] {
        let session = session();
        let (first, cookies) = storage_requests(&session, A);
        let (other, other_cookies) = storage_requests(&session, B);
        populate_network_storage(&first, &cookies);
        populate_network_storage(&other, &other_cookies);
        let key = first.storage_key().unwrap();
        let before = session.network_storage_debug_snapshot(None);
        let first_usage = session.network_storage_debug_snapshot(Some(&key));
        assert_eq!(
            (before.cache.usage.entries, before.cookies.usage.entries),
            (2, 2)
        );
        assert_eq!(
            (
                first_usage.cache.usage.entries,
                first_usage.cookies.usage.entries
            ),
            (1, 1)
        );
        for secret in [
            "private-a.test",
            "private-b.test",
            "private-query",
            "private-value",
        ] {
            assert!(!format!("{before:?} {first_usage:?}").contains(secret));
        }

        let foreign = super::session();
        let foreign_key = storage_requests(&foreign, A).0.storage_key().unwrap();
        assert_eq!(
            session.clear_network_storage(All, Some(&foreign_key)),
            Default::default()
        );
        assert_eq!(session.network_storage_debug_snapshot(None), before);

        session.advance_clock(Duration::from_secs(2)).unwrap();
        let removed = session.clear_network_storage(selection, scoped.then_some(&key));
        let clearing_cache = selection != Cookies;
        let clearing_cookies = selection != Cache;
        let to_remove = if scoped { first_usage } else { before.clone() };
        assert_eq!(
            removed.cache,
            if clearing_cache {
                to_remove.cache.usage
            } else {
                StorageUsage::default()
            }
        );
        assert_eq!(
            removed.cookies,
            if clearing_cookies {
                to_remove.cookies.usage
            } else {
                StorageUsage::default()
            }
        );
        let after = session.network_storage_debug_snapshot(None);
        assert_eq!(after.boundary, before.boundary);
        assert_eq!(after.cache.cleared_entries, removed.cache.entries as u64);
        assert_eq!(
            after.cookies.cleared_entries,
            removed.cookies.entries as u64
        );
        assert_eq!(
            after.cache.usage.bytes + removed.cache.bytes,
            before.cache.usage.bytes
        );
        assert_eq!(
            after.cookies.usage.bytes + removed.cookies.bytes,
            before.cookies.usage.bytes
        );
        assert_eq!(session.capture().now(), UNIX_EPOCH + Duration::from_secs(2));

        for (index, origin) in [A, B].into_iter().enumerate() {
            let (cache, cookies) = storage_requests(&session, origin);
            let affected = !scoped || index == 0;
            if affected && clearing_cache {
                let result = run_session(&cache, [step(|r| reply(r, 200, &[], NEW))]);
                assert!(!success(&result, NEW).was_cached());
            } else {
                assert!(success(&run_session(&cache, []), OLD).was_cached());
            }
            let expected =
                (!(affected && clearing_cookies)).then_some(b"secret=private-value".as_slice());
            success(
                &run_session(
                    &cookies,
                    [step(move |r| {
                        assert_eq!(r.headers().values("cookie").next(), expected);
                        reply(r, 200, &[], b"")
                    })],
                ),
                b"",
            );
        }
    }
}

#[test]
fn at9_clear_rejects_late_fetch_writes_and_private_teardown_discards_both_stores() {
    const ORIGIN: &str = "https://private.test/";
    let private = session();
    let persistent = StorageSession::with_fixed_clock(
        private.capture().boundary().profile(),
        StorageMode::Persistent,
        UNIX_EPOCH,
    );
    let (cache, cookies) = storage_requests(&private, ORIGIN);
    let (profile_cache, profile_cookies) = storage_requests(&persistent, ORIGIN);
    populate_network_storage(&profile_cache, &profile_cookies);

    let clearing = private.clone();
    success(
        &run_session(
            &cache,
            [step(move |r| {
                clearing.clear_network_storage(
                    NetworkStorageSelection::Cache,
                    r.storage_key().as_ref(),
                );
                reply(r, 200, &[FRESH], OLD)
            })],
        ),
        OLD,
    );
    let clearing = private.clone();
    success(
        &run_session(
            &cookies,
            [step(move |r| {
                clearing.clear_network_storage(
                    NetworkStorageSelection::Cookies,
                    r.storage_key().as_ref(),
                );
                reply(r, 200, &[("set-cookie", "late=yes")], b"")
            })],
        ),
        b"",
    );
    let empty = private.network_storage_debug_snapshot(None);
    assert_eq!(
        (empty.cache.usage, empty.cookies.usage),
        (StorageUsage::default(), StorageUsage::default())
    );

    let (cache, cookies) = storage_requests(&private, ORIGIN);
    populate_network_storage(&cache, &cookies);
    let context = private.capture();
    drop(private);
    success(
        &run_session(&cache, [step(|r| reply(r, 200, &[FRESH], NEW))]),
        NEW,
    );
    success(
        &run_session(
            &cookies,
            [step(|r| {
                assert!(r.headers().values("cookie").next().is_none());
                reply(r, 200, &[("set-cookie", "late=yes")], b"")
            })],
        ),
        b"",
    );
    assert_eq!(
        context
            .http_cache()
            .lock()
            .unwrap()
            .storage_debug(None)
            .usage,
        StorageUsage::default()
    );
    assert_eq!(
        context
            .cookie_jar()
            .lock()
            .unwrap()
            .storage_debug(None)
            .usage,
        StorageUsage::default()
    );
    assert!(success(&run_session(&profile_cache, []), OLD).was_cached());
    success(
        &run_session(
            &profile_cookies,
            [step(|r| {
                assert_eq!(
                    r.headers().values("cookie").next(),
                    Some(b"secret=private-value".as_slice())
                );
                reply(r, 200, &[], b"")
            })],
        ),
        b"",
    );
}

#[test]
fn at6_incomplete_ineligible_and_oversized_responses_are_never_replayed() {
    let session = session();
    let issued = request(&session, URL, TOP);
    let events = run_session(
        &issued,
        [step(|r| {
            let mut builder = FakeNetworkBuilder::new();
            builder
                .register_response(
                    r.current_url(),
                    r.method(),
                    FakeResponse::new(
                        HttpStatus::try_from(200).unwrap(),
                        fields(&[FRESH]),
                        OLD.to_vec(),
                        Some(r.transport_target().as_str().into()),
                    )
                    .with_read_failure_after(4)
                    .unwrap(),
                )
                .unwrap();
            builder.build()
        })],
    );
    assert!(matches!(events.last(), Some(NetEvent::Error { .. })));

    let large = vec![b'x'; MAX_CACHE_BODY_BYTES + 1];
    let events = run_session(&issued, [step(move |r| reply(r, 200, &[FRESH], &large))]);
    assert!(
        matches!(events.last(), Some(NetEvent::Done { body, .. }) if body.delivered_bytes() == MAX_CACHE_BODY_BYTES + 1)
    );
    let events = run_session(
        &issued,
        [step(|r| {
            reply(r, 200, &[("cache-control", "no-store")], OLD)
        })],
    );
    assert!(!success(&events, OLD).was_cached());
    let events = run_session(&issued, [step(|r| reply(r, 200, &[FRESH], NEW))]);
    assert!(!success(&events, NEW).was_cached());
}

#[test]
fn at6_retry_stores_after_304_revocation_only_if_the_slot_is_still_empty() {
    const CONCURRENT: &[u8] = b"concurrent representation";
    for competing_write in [false, true] {
        let session = session();
        let issued = request(&session, URL, TOP);
        let events = run_session(
            &issued,
            [step(|r| reply(r, 200, &[STALE, ("etag", ETAG)], OLD))],
        );
        success(&events, OLD);

        let cache = Arc::clone(issued.storage_context().unwrap().http_cache());
        let events = run_session(
            &issued,
            [
                step(|r| {
                    validators(r, Some(ETAG), None);
                    reply(
                        r,
                        304,
                        &[("cache-control", "no-store"), ("etag", ETAG)],
                        b"",
                    )
                }),
                step(move |r| {
                    validators(r, None, None);
                    if competing_write {
                        seed(&cache, r, fields(&[FRESH]), CONCURRENT);
                    }
                    reply(r, 200, &[FRESH], NEW)
                }),
            ],
        );
        assert!(!success(&events, NEW).was_cached());
        let expected = if competing_write { CONCURRENT } else { NEW };
        assert!(success(&run_session(&issued, []), expected).was_cached());
    }
}
