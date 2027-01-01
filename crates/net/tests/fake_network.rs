use addressing::{BrowserUrl, ResourceAddress, ResourceKind as Purpose};
use core_types::ResourceKind as Route;
use net::{
    FetchRequest, HttpHeaders, HttpStatus, NetEvent, NetworkErrorKind, RequestAdmissionError,
    RequestMethod, StorageMode, StorageProfileId, StorageRequestContext, StorageSession,
    fake::{FakeFixtureError, FakeNetwork, FakeNetworkBuilder, FakeResponse},
    http_cache::{
        CacheLookup, CacheMissReason, CacheStorageDecision, CacheTimes, FreshnessState, HttpCache,
        HttpCacheKey, StaleReason,
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const URL: &str = "https://fixture.invalid/data";

#[test]
fn http_cache_selects_and_ages_a_completed_fetch_representation() {
    let session = StorageSession::with_fixed_clock(
        StorageProfileId(1),
        StorageMode::Ephemeral,
        std::time::UNIX_EPOCH,
    );
    let context = session.capture();
    let request = request(URL, Route::Html, 1)
        .with_storage_context(context.clone(), StorageRequestContext::TopLevelNavigation);
    let mut headers = HttpHeaders::new();
    headers.append("cache-control", b"max-age=10").unwrap();
    headers.append("vary", b"accept").unwrap();
    headers.append("age", b"2").unwrap();
    let network = network(
        URL,
        FakeResponse::new(
            HttpStatus::try_from(200).unwrap(),
            headers,
            b"completed fetch".to_vec(),
            Some(URL.into()),
        ),
    );
    let events = collect(&network, request.clone(), Route::Html, CancelAt::Never);
    let body = events
        .iter()
        .filter_map(|event| match event {
            NetEvent::Chunk { chunk, .. } => Some(chunk.as_slice()),
            _ => None,
        })
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    let key = HttpCacheKey::for_request(&request).unwrap();
    let mut cache = HttpCache::default();
    assert_eq!(
        cache.store(
            key.clone(),
            request.headers(),
            events.last().unwrap(),
            &body,
            CacheTimes {
                stored_at: context.now(),
                response_time: None,
                request_time: None,
            },
        ),
        CacheStorageDecision::Stored
    );
    let CacheLookup::Hit {
        entry,
        freshness,
        vary_fields_matched,
    } = cache.lookup(&key, request.headers(), context.now())
    else {
        panic!("completed Fetch response should be present");
    };
    assert_eq!(vary_fields_matched, 1);
    assert_eq!(freshness.state, FreshnessState::Fresh);
    assert_eq!(entry.body(), b"completed fetch");
    assert_eq!(entry.response_url().as_str(), URL);

    let mut different_accept = HttpHeaders::new();
    different_accept.append("accept", b"text/css").unwrap();
    assert!(matches!(
        cache.lookup(&key, &different_accept, context.now()),
        CacheLookup::Miss(CacheMissReason::VaryMismatch { field: "accept" })
    ));
    session.advance_clock(Duration::from_secs(8)).unwrap();
    assert!(matches!(
        cache.lookup(&key, request.headers(), context.now()),
        CacheLookup::Hit { freshness, .. }
            if freshness.state == FreshnessState::Stale(StaleReason::Expired)
    ));
}

#[test]
fn ai8_fake_length_outcomes_do_not_claim_http_framing() {
    use net::DeclaredContentLength as Length;
    for (value, expected) in [
        ("7", Length::Value(7)),
        ("7,8", Length::Conflicting),
        ("+7", Length::Unusable),
        ("18446744073709551616", Length::OutOfRange),
    ] {
        let mut headers = HttpHeaders::new();
        headers.append("content-length", value.as_bytes()).unwrap();
        let network = network(
            URL,
            FakeResponse::new(
                HttpStatus::try_from(200).unwrap(),
                headers,
                b"abc".to_vec(),
                Some(URL.into()),
            ),
        );
        let events = collect(
            &network,
            request(URL, Route::Html, 8),
            Route::Html,
            CancelAt::Never,
        );
        let facts = success(&events);
        assert_eq!(facts.declared_content_length(), expected);
        assert!(
            matches!(events.last(), Some(NetEvent::Done { body, .. }) if body.delivered_bytes() == 3)
        );
    }
}

fn url(value: &str) -> BrowserUrl {
    BrowserUrl::parse(value).unwrap().url
}

fn request(value: &str, route: Route, id: u64) -> FetchRequest {
    let purpose = match route {
        Route::Html => Purpose::Document,
        Route::Css => Purpose::Stylesheet,
        Route::Image => Purpose::Image,
    };
    FetchRequest::try_new(
        id,
        ResourceAddress::new(url(value), purpose),
        RequestMethod::Get,
        HttpHeaders::new(),
        None,
        None,
    )
    .unwrap()
}

fn reply(status: u16, body: Vec<u8>) -> FakeResponse {
    FakeResponse::new(
        HttpStatus::try_from(status).unwrap(),
        HttpHeaders::new(),
        body,
        Some(URL.into()),
    )
}

fn network(target: &str, response: FakeResponse) -> FakeNetwork {
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_response(&url(target), RequestMethod::Get, response)
        .unwrap();
    builder.build()
}

#[derive(Clone, Copy)]
enum CancelAt {
    Never,
    Before,
    Start,
    Chunk,
}

/// Only channel disconnection completes collection; a deadline is a failure.
fn collect(
    network: &FakeNetwork,
    request: FetchRequest,
    route: Route,
    cancel: CancelAt,
) -> Vec<NetEvent> {
    let id = request.request_id();
    let issued = request.legacy_issued_url(route).unwrap();
    let token = Arc::new(AtomicBool::new(matches!(cancel, CancelAt::Before)));
    let flag = token.clone();
    let (tx, rx) = mpsc::channel();
    network
        .fetch_stream(
            request,
            route,
            token,
            Arc::new(move |event| {
                if matches!(
                    (cancel, &event),
                    (CancelAt::Start, NetEvent::Start { .. })
                        | (CancelAt::Chunk, NetEvent::Chunk { .. })
                ) {
                    flag.store(true, Ordering::Release);
                }
                tx.send(event).unwrap();
            }),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut events = Vec::new();
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(event) => events.push(event),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                panic!("Fetch worker did not close its callback channel")
            }
        }
    }
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, NetEvent::Done { .. } | NetEvent::Error { .. }))
            .count(),
        1
    );
    assert!(matches!(
        events.last(),
        Some(NetEvent::Done { .. } | NetEvent::Error { .. })
    ));
    let mut start = None;
    let mut delivered = 0;
    for (index, event) in events.iter().enumerate() {
        match event {
            NetEvent::Start {
                request_id,
                response,
            } => {
                assert_eq!(*request_id, id);
                assert_eq!(index, 0);
                assert!(start.replace(response).is_none());
                assert_eq!(response.requested_url(), issued);
            }
            NetEvent::Chunk {
                request_id,
                url,
                chunk,
            } => {
                assert!(start.is_some());
                assert_eq!(*request_id, id);
                assert_eq!(url, &issued);
                delivered += chunk.len();
            }
            NetEvent::Done {
                request_id,
                response,
                body,
            } => {
                assert_eq!(*request_id, id);
                assert_eq!(start, Some(response));
                assert!(body.matches_route(route));
                assert_eq!(body.delivered_bytes(), delivered);
            }
            NetEvent::Error {
                request_id,
                url,
                error_kind,
                response,
                body,
                ..
            } => {
                assert_eq!(*request_id, id);
                assert_eq!(url, &issued);
                if let Some(started) = start {
                    assert_eq!(response.as_ref(), Some(started));
                }
                if let Some(body) = body {
                    if start.is_none() {
                        // Shared response admission can reject before Start,
                        // retaining acquired facts and exactly zero progress.
                        assert!(response.is_some());
                        assert_eq!(delivered, 0);
                        assert!(
                            matches!(
                                error_kind,
                                NetworkErrorKind::UnsupportedResponse
                                    | NetworkErrorKind::MalformedResponse
                                    | NetworkErrorKind::Redirect(_)
                                    | NetworkErrorKind::Cancelled
                            ) || !response.as_ref().unwrap().redirect_chain().is_empty(),
                            "pre-Start backend failure with progress requires prior acquired redirect context"
                        );
                    }
                    assert!(body.matches_route(route));
                    assert_eq!(body.delivered_bytes(), delivered);
                } else {
                    assert_eq!(delivered, 0);
                }
            }
        }
    }
    events
}

fn body(events: &[NetEvent]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|event| match event {
            NetEvent::Chunk { chunk, .. } => Some(chunk.as_slice()),
            _ => None,
        })
        .flatten()
        .copied()
        .collect()
}

fn success(events: &[NetEvent]) -> &net::NetworkResponseInfo {
    let Some(NetEvent::Done { response, .. }) = events.last() else {
        panic!("expected Done: {events:?}")
    };
    response
}

fn failure(events: &[NetEvent], expected: NetworkErrorKind) {
    assert!(
        matches!(events.last(), Some(NetEvent::Error { error_kind, .. }) if *error_kind == expected),
        "{events:?}"
    );
}

#[test]
fn ai4_routes_use_ah_normalization_and_exclude_fragments() {
    let network = network(
        "HTTPS://FIXTURE.invalid:443/a/../data#registered",
        reply(200, b"matched".to_vec()),
    );
    for spelling in [
        URL,
        "https://fixture.invalid/data#",
        "https://fixture.invalid/data#another",
    ] {
        let events = collect(
            &network,
            request(spelling, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        success(&events);
        assert_eq!(body(&events), b"matched");
    }
}

#[test]
fn ai4_queries_remain_distinct() {
    let queries = [
        "", "?", "?a=1&a=2", "?a=2&a=1", "?a=1", "?a=%31", "?a=1&a=1",
    ];
    let mut builder = FakeNetworkBuilder::new();
    for (i, query) in queries.iter().enumerate() {
        builder
            .register_response(
                &url(&format!("{URL}{query}")),
                RequestMethod::Get,
                reply(200, vec![i as u8]),
            )
            .unwrap();
    }
    let network = builder.build();
    for (i, query) in queries.iter().enumerate() {
        let events = collect(
            &network,
            request(&format!("{URL}{query}#fragment"), Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        success(&events);
        assert_eq!(body(&events), [i as u8]);
    }
}

#[test]
fn ai4_exact_issuance_survives_route_equivalence() {
    let issued = "https://fixture.invalid/data?x=1&x=2#original";
    let network = network(issued, reply(200, vec![1]));
    for route in [Route::Html, Route::Css, Route::Image] {
        let events = collect(&network, request(issued, route, 17), route, CancelAt::Never);
        let response = success(&events);
        assert_eq!(response.original_url().as_str(), issued);
        assert_eq!(
            response.requested_url(),
            if route == Route::Css {
                "https://fixture.invalid/data?x=1&x=2"
            } else {
                issued
            }
        );
        assert_eq!(response.reported_response_url(), Some(URL));
    }
}

#[test]
fn ai4_duplicate_routes_are_rejected_atomically() {
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_response(&url(URL), RequestMethod::Get, reply(200, vec![1]))
        .unwrap();
    for target in [URL, "https://FIXTURE.invalid:443/data#same"] {
        assert_eq!(
            builder.register_network_error(
                &url(target),
                RequestMethod::Get,
                NetworkErrorKind::Backend
            ),
            Err(FakeFixtureError::DuplicateRoute)
        );
        assert_eq!(
            builder.register_response(&url(target), RequestMethod::Get, reply(500, vec![2])),
            Err(FakeFixtureError::DuplicateRoute)
        );
    }
    let events = collect(
        &builder.build(),
        request(URL, Route::Html, 1),
        Route::Html,
        CancelAt::Never,
    );
    assert_eq!(success(&events).status_code(), Some(200));
    assert_eq!(body(&events), [1]);
}

#[test]
fn ai4_repeated_requests_have_fresh_bodies_and_provenance() {
    fn thread_safe<T: Send + Sync>() {}
    thread_safe::<FakeNetwork>();
    let network = network(URL, reply(200, vec![0, 255, 128]));
    let workers: Vec<_> = (1..=4)
        .map(|id| {
            let network = network.clone();
            std::thread::spawn(move || {
                collect(
                    &network,
                    request(&format!("{URL}#{id}"), Route::Html, id),
                    Route::Html,
                    CancelAt::Never,
                )
            })
        })
        .collect();
    for (index, worker) in workers.into_iter().enumerate() {
        let events = worker.join().unwrap();
        assert_eq!(body(&events), [0, 255, 128]);
        assert_eq!(
            success(&events).original_url().as_str(),
            format!("{URL}#{}", index + 1)
        );
    }
}

#[test]
fn ai4_empty_and_binary_bodies() {
    for bytes in [vec![], vec![0, 255, 128, b'\n']] {
        for route in [Route::Html, Route::Css, Route::Image] {
            let events = collect(
                &network(URL, reply(200, bytes.clone())),
                request(URL, route, 1),
                route,
                CancelAt::Never,
            );
            success(&events);
            assert_eq!(body(&events), bytes);
        }
    }
}

#[test]
fn ai4_ordered_and_repeated_headers() {
    let expected: Vec<(&str, &[u8])> = vec![
        ("x-a", b"first"),
        ("set-cookie", b"a=1"),
        ("x-b", &[128, 255]),
        ("set-cookie", b"b=2"),
        ("x-a", b"last"),
    ];
    let mut headers = HttpHeaders::new();
    for (name, value) in &expected {
        headers.append(name, value).unwrap();
    }
    let response = FakeResponse::new(
        HttpStatus::try_from(200).unwrap(),
        headers,
        vec![],
        Some(URL.into()),
    );
    let events = collect(
        &network(URL, response),
        request(URL, Route::Html, 1),
        Route::Html,
        CancelAt::Never,
    );
    assert_eq!(
        success(&events).headers().iter().collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn ai4_http_404_500_are_responses_all_routes() {
    for route in [Route::Html, Route::Css, Route::Image] {
        for status in [404, 500] {
            let events = collect(
                &network(URL, reply(status, b"error body".to_vec())),
                request(URL, route, 1),
                route,
                CancelAt::Never,
            );
            assert_eq!(success(&events).status_code(), Some(status));
            assert_eq!(body(&events), b"error body");
        }
    }
}

#[test]
fn ai6_failed_next_acquisition_preserves_source_location_and_entered_history() {
    let mut headers = HttpHeaders::new();
    headers.append("Location", b"/target").unwrap();
    let response = FakeResponse::new(
        HttpStatus::try_from(302).unwrap(),
        headers,
        b"redirect body".to_vec(),
        Some(URL.into()),
    );
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_response(&url(URL), RequestMethod::Get, response)
        .unwrap();
    builder
        .register_network_error(
            &url("https://fixture.invalid/target"),
            RequestMethod::Get,
            NetworkErrorKind::Backend,
        )
        .unwrap();
    let events = collect(
        &builder.build(),
        request(URL, Route::Html, 1),
        Route::Html,
        CancelAt::Never,
    );
    // The configured target failure must be reached through actual traversal.
    // Retain source metadata, not an invented response for the failed target.
    let [
        NetEvent::Error {
            error_kind: NetworkErrorKind::Backend,
            response: Some(response),
            body: Some(progress),
            ..
        },
    ] = events.as_slice()
    else {
        panic!("redirect admission must be terminal: {events:?}");
    };
    assert_eq!(response.status_code(), Some(302));
    assert_eq!(response.redirect_chain().len(), 1);
    assert_eq!(
        response.redirect_chain()[0].target_url().as_str(),
        "https://fixture.invalid/target"
    );
    assert_eq!(
        response.headers().values("location").next(),
        Some(b"/target".as_slice())
    );
    assert_eq!(progress.delivered_bytes(), 0);
    assert!(body(&events).is_empty());
}

#[test]
fn ai4_missing_route_has_no_fallback() {
    let events = collect(
        &FakeNetworkBuilder::new().build(),
        request(URL, Route::Html, 1),
        Route::Html,
        CancelAt::Never,
    );
    failure(&events, NetworkErrorKind::Backend);
    assert!(
        matches!(&events[..], [NetEvent::Error { response: None, body: None, error, .. }] if error == "fake network route not found")
    );
}

#[test]
fn ai4_configured_pre_response_failure() {
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_network_error(&url(URL), RequestMethod::Get, NetworkErrorKind::Backend)
        .unwrap();
    let network = builder.build();
    for _ in 0..2 {
        let events = collect(
            &network,
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        failure(&events, NetworkErrorKind::Backend);
        assert!(
            matches!(&events[..], [NetEvent::Error { response: None, body: None, error, .. }] if error == "HTTP acquisition failed")
        );
    }
}

#[test]
fn ai7_typed_acquisition_failures_are_repeatable_and_configuration_is_atomic() {
    for kind in [
        NetworkErrorKind::DnsFailure,
        NetworkErrorKind::ConnectionFailure,
        NetworkErrorKind::TlsFailure,
        NetworkErrorKind::Timeout,
        NetworkErrorKind::Backend,
    ] {
        let mut builder = FakeNetworkBuilder::new();
        assert_eq!(
            builder.register_network_error(
                &url(URL),
                RequestMethod::Get,
                NetworkErrorKind::Cancelled
            ),
            Err(FakeFixtureError::InvalidNetworkErrorKind)
        );
        builder
            .register_network_error(&url(URL), RequestMethod::Get, kind)
            .unwrap();
        let network = builder.build();
        for id in [1, 2] {
            let events = collect(
                &network,
                request(URL, Route::Html, id),
                Route::Html,
                CancelAt::Never,
            );
            failure(&events, kind);
            assert!(matches!(
                events.as_slice(),
                [NetEvent::Error {
                    response: None,
                    body: None,
                    ..
                }]
            ));
        }
    }
}

#[test]
fn ai7_typed_reader_faults_keep_offsets_context_and_http_status_independent() {
    use std::io::ErrorKind;
    for (kind, expected) in [
        (ErrorKind::TimedOut, NetworkErrorKind::Timeout),
        (
            ErrorKind::ConnectionReset,
            NetworkErrorKind::ConnectionFailure,
        ),
        (ErrorKind::WouldBlock, NetworkErrorKind::Read),
        (ErrorKind::UnexpectedEof, NetworkErrorKind::Read),
        (ErrorKind::InvalidData, NetworkErrorKind::Read),
    ] {
        for route in [Route::Html, Route::Css, Route::Image] {
            for offset in [0, 3] {
                let net = network(
                    URL,
                    reply(500, b"abc".to_vec())
                        .with_read_error_after(offset, kind)
                        .unwrap(),
                );
                for id in [1, 2] {
                    let events = collect(&net, request(URL, route, id), route, CancelAt::Never);
                    failure(&events, expected);
                    assert_eq!(body(&events), &b"abc"[..offset]);
                    assert!(
                        matches!(events.last(), Some(NetEvent::Error { response: Some(response), body: Some(progress), .. }) if response.status_code() == Some(500) && progress.delivered_bytes() == offset)
                    );
                }
            }
        }
    }
    assert_eq!(
        reply(200, vec![1])
            .with_read_error_after(2, ErrorKind::TimedOut)
            .unwrap_err(),
        FakeFixtureError::InvalidBodyFailureOffset
    );
    assert_eq!(
        reply(200, vec![1])
            .with_read_error_after(0, ErrorKind::Interrupted)
            .unwrap_err(),
        FakeFixtureError::InvalidBodyReadErrorKind
    );
}

#[test]
fn ai4_invalid_response_provenance() {
    for (reported, kind) in [
        (None, NetworkErrorKind::MalformedResponse),
        (Some(""), NetworkErrorKind::MalformedResponse),
        (
            Some("https://a.invalid:bad/"),
            NetworkErrorKind::MalformedResponse,
        ),
        (
            Some("file:///private"),
            NetworkErrorKind::UnsupportedResponse,
        ),
    ] {
        let response = FakeResponse::new(
            HttpStatus::try_from(200).unwrap(),
            HttpHeaders::new(),
            vec![1],
            reported.map(str::to_owned),
        );
        let events = collect(
            &network(URL, response),
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        failure(&events, kind);
        assert!(
            matches!(&events[..], [NetEvent::Error { response: Some(info), body: None, .. }] if info.reported_response_url() == reported)
        );
    }
}

#[test]
fn ai4_informational_response_fails_shared_admission() {
    let events = collect(
        &network(URL, reply(103, vec![])),
        request(URL, Route::Html, 1),
        Route::Html,
        CancelAt::Never,
    );
    failure(&events, NetworkErrorKind::UnsupportedResponse);
    assert!(matches!(
        &events[..],
        [NetEvent::Error {
            response: None,
            body: None,
            ..
        }]
    ));
}

#[test]
fn ai4_null_body_statuses_ignore_fixture_reader() {
    for status in [204, 205, 304] {
        let network = network(
            URL,
            reply(status, vec![1]).with_read_failure_after(0).unwrap(),
        );
        let events = collect(
            &network,
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        if status == 205 {
            // Historical fixture: 205 must now verify its reader and surface
            // this configured failure; 204/304 remain head-terminated.
            failure(&events, NetworkErrorKind::Read);
            assert!(
                matches!(&events[..], [NetEvent::Start { .. }, NetEvent::Error { response: Some(response), body: Some(body), .. }] if response.status_code() == Some(205) && body.delivered_bytes() == 0)
            );
        } else {
            assert_eq!(success(&events).status_code(), Some(status));
            assert!(
                matches!(&events[..], [NetEvent::Start { .. }, NetEvent::Done { body, .. }] if body.delivered_bytes() == 0)
            );
        }
        let cancelled = collect(
            &network,
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Start,
        );
        failure(&cancelled, NetworkErrorKind::Cancelled);
    }
}

#[test]
fn ai5c_fake_205_verifies_content_on_every_route() {
    for route in [Route::Html, Route::Css, Route::Image] {
        for content in [vec![], vec![1]] {
            let network = network(URL, reply(205, content.clone()));
            let events = collect(&network, request(URL, route, 42), route, CancelAt::Never);
            if content.is_empty() {
                assert_eq!(success(&events).status_code(), Some(205));
            } else {
                failure(&events, NetworkErrorKind::MalformedResponse);
            }
            assert!(body(&events).is_empty());
            let cancelled = collect(&network, request(URL, route, 42), route, CancelAt::Start);
            failure(&cancelled, NetworkErrorKind::Cancelled);
        }
    }
}

#[test]
fn ai4_partial_read_failure_retains_facts_and_counts() {
    let network = network(
        URL,
        reply(500, vec![0, 255, 128, 7, 8])
            .with_read_failure_after(3)
            .unwrap(),
    );
    for _ in 0..2 {
        let events = collect(
            &network,
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        failure(&events, NetworkErrorKind::Read);
        assert_eq!(body(&events), [0, 255, 128]);
        assert!(
            matches!(events.last(), Some(NetEvent::Error { response: Some(info), body: Some(progress), error, .. }) if info.status_code() == Some(500) && progress.delivered_bytes() == 3 && error == "response body read failed")
        );
    }
}

#[test]
fn ai4_read_failure_offsets_are_validated() {
    assert_eq!(
        reply(200, vec![1]).with_read_failure_after(2).unwrap_err(),
        FakeFixtureError::InvalidBodyFailureOffset
    );
    for offset in [0, 1] {
        let events = collect(
            &network(
                URL,
                reply(200, vec![1]).with_read_failure_after(offset).unwrap(),
            ),
            request(URL, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        failure(&events, NetworkErrorKind::Read);
        assert_eq!(body(&events).len(), offset);
    }
}

#[test]
fn ai4_cancel_after_start_and_chunk() {
    let network = network(
        URL,
        reply(200, vec![1, 2, 3, 4])
            .with_read_failure_after(3)
            .unwrap(),
    );
    for (cancel, bytes) in [
        (CancelAt::Before, 0),
        (CancelAt::Start, 0),
        (CancelAt::Chunk, 3),
    ] {
        let events = collect(&network, request(URL, Route::Html, 1), Route::Html, cancel);
        failure(&events, NetworkErrorKind::Cancelled);
        assert_eq!(body(&events).len(), bytes);
        if matches!(cancel, CancelAt::Before) {
            assert!(matches!(
                &events[..],
                [NetEvent::Error {
                    response: None,
                    body: None,
                    ..
                }]
            ));
        }
    }
}

#[test]
fn ai4_exact_and_over_limit_for_each_route() {
    for (route, cap) in [
        (Route::Html, 10 * 1024 * 1024),
        (Route::Css, 2 * 1024 * 1024),
        (Route::Image, 20 * 1024 * 1024),
    ] {
        for extra in [0, 1] {
            let events = collect(
                &network(URL, reply(200, vec![128; cap + extra])),
                request(URL, route, 1),
                route,
                CancelAt::Never,
            );
            assert_eq!(body(&events).len(), cap);
            assert!(body(&events).iter().all(|&byte| byte == 128));
            if extra == 0 {
                success(&events);
            } else {
                failure(
                    &events,
                    NetworkErrorKind::ResourceLimit(net::ResourceLimitKind::DecodedBody),
                );
            }
        }
    }
}

#[test]
fn ai4_fake_rejects_file_and_incompatible_routes() {
    let mut builder = FakeNetworkBuilder::new();
    assert_eq!(
        builder.register_network_error(
            &url("file:///private/fixture"),
            RequestMethod::Get,
            NetworkErrorKind::Backend
        ),
        Err(FakeFixtureError::UnsupportedScheme)
    );
    let network = builder.build();
    for (target, purpose_route, execution_route, expected) in [
        (
            "file:///private/fixture",
            Route::Html,
            Route::Html,
            RequestAdmissionError::UnsupportedScheme,
        ),
        (
            URL,
            Route::Css,
            Route::Html,
            RequestAdmissionError::IncompatibleExecutionRoute,
        ),
    ] {
        let (tx, rx) = mpsc::channel();
        assert_eq!(
            network.fetch_stream(
                request(target, purpose_route, 1),
                execution_route,
                Arc::new(AtomicBool::new(false)),
                Arc::new(move |event| {
                    tx.send(event).unwrap();
                })
            ),
            Err(expected)
        );
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
    assert_eq!(
        RequestMethod::try_from("HEAD"),
        Err(RequestAdmissionError::UnsupportedMethod)
    );
}

#[test]
fn ai4_fake_http_https_execution_is_in_memory() {
    for target in ["http://fixture.invalid/data", URL] {
        let events = collect(
            &network(target, reply(200, b"memory".to_vec())),
            request(target, Route::Html, 1),
            Route::Html,
            CancelAt::Never,
        );
        success(&events);
        assert_eq!(body(&events), b"memory");
    }
}

#[test]
fn ai4_fake_debug_is_bounded_and_redacted() {
    let private = "https://PRIVATE.invalid/SECRET?TOKEN=hidden#password";
    let mut headers = HttpHeaders::new();
    headers.append("X-SECRET", b"PRIVATE header").unwrap();
    let response = FakeResponse::new(
        HttpStatus::try_from(200).unwrap(),
        headers,
        b"PRIVATE body".to_vec(),
        Some(private.into()),
    );
    let text = format!("{response:?} {response:#?}");
    let mut builder = FakeNetworkBuilder::new();
    builder
        .register_response(&url(private), RequestMethod::Get, response)
        .unwrap();
    let text = format!("{text} {builder:?} {builder:#?}");
    let text = format!("{text} {:?}", builder.build());
    for sensitive in ["PRIVATE", "SECRET", "TOKEN", "hidden", "password"] {
        assert!(!text.contains(sensitive), "{text}");
    }
    assert!(text.len() < 1000);
}

#[test]
fn ai9_observed_acquisitions_are_actual_isolated_and_redacted() {
    use net::fake::{FakeAcquisitionEvent as Event, FakeAcquisitionResult as Result};
    let network = network(URL, reply(404, vec![0, 255]));
    let mut workers = Vec::new();
    for id in 10..14 {
        let network = network.clone();
        workers.push(std::thread::spawn(move || {
            let (events_tx, events_rx) = mpsc::channel();
            let (attempts_tx, attempts_rx) = mpsc::channel();
            network.fetch_stream_observed(request(URL, Route::Html, id), Route::Html,
                Arc::new(AtomicBool::new(false)),
                Arc::new(move |e| events_tx.send(e).unwrap()),
                Arc::new(move |a| attempts_tx.send(a).unwrap())).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut events = Vec::new();
            loop {
                assert!(Instant::now() < deadline, "absolute event deadline");
                match events_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(e) => events.push(e),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(e) => panic!("producer did not close: {e}"),
                }
            }
            assert_eq!(body(&events), [0,255]);
            assert!(matches!(events.last(), Some(NetEvent::Done{..})));
            let mut attempts = Vec::new();
            loop {
                assert!(Instant::now() < deadline, "absolute observer deadline");
                match attempts_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(a) => attempts.push(a),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(e) => panic!("observer did not close: {e}"),
                }
            }
            assert!(matches!(attempts.as_slice(), [Event::Entered{request,route:Route::Html},Event::Returned{result:Result::Response(response)}]
                if request.request_id()==id && response.status_code()==Some(404)));
            assert!(!format!("{attempts:#?}").contains("fixture.invalid"));
        }));
    }
    for worker in workers {
        worker.join().unwrap();
    }
}

#[test]
fn ai9_observed_rejection_cancellation_and_missing_route_are_distinct() {
    use net::fake::{FakeAcquisitionEvent as Event, FakeAcquisitionResult as Result};
    for (target, cancelled) in [("file:///fixture", false), (URL, true), (URL, false)] {
        let network = FakeNetworkBuilder::new().build();
        let (events_tx, events_rx) = mpsc::channel();
        let (attempts_tx, attempts_rx) = mpsc::channel();
        let admission = network.fetch_stream_observed(
            request(target, Route::Html, 1),
            Route::Html,
            Arc::new(AtomicBool::new(cancelled)),
            Arc::new(move |e| {
                let _ = events_tx.send(e);
            }),
            Arc::new(move |a| {
                let _ = attempts_tx.send(a);
            }),
        );
        if target.starts_with("file:") {
            assert_eq!(admission, Err(RequestAdmissionError::UnsupportedScheme));
            assert!(matches!(
                events_rx.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ));
            assert!(matches!(
                attempts_rx.try_recv(),
                Err(mpsc::TryRecvError::Disconnected)
            ));
        } else {
            admission.unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut events = Vec::new();
            loop {
                assert!(Instant::now() < deadline, "absolute event deadline");
                match events_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(e) => events.push(e),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(e) => panic!("event producer did not close: {e}"),
                }
            }
            let mut attempts = Vec::new();
            loop {
                assert!(Instant::now() < deadline, "absolute observer deadline");
                match attempts_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(a) => attempts.push(a),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(e) => panic!("observer did not close: {e}"),
                }
            }
            if cancelled {
                assert!(matches!(
                    events.as_slice(),
                    [NetEvent::Error {
                        error_kind: NetworkErrorKind::Cancelled,
                        response: None,
                        ..
                    }]
                ));
                assert!(attempts.is_empty());
            } else {
                assert!(matches!(
                    events.as_slice(),
                    [NetEvent::Error {
                        error_kind: NetworkErrorKind::Backend,
                        response: None,
                        ..
                    }]
                ));
                assert!(matches!(
                    attempts.as_slice(),
                    [
                        Event::Entered { .. },
                        Event::Returned {
                            result: Result::MissingRoute
                        }
                    ]
                ));
            }
        }
    }
}
