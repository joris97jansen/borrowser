use super::*;
use crate::CacheMode;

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
