use super::*;
use crate::{
    CacheMode, FetchRequest, HttpHeaders, NetEvent, RequestMethod, StorageRequestContext,
    backend::{AcquiredHttpResponse, HttpAcquireError, HttpResponseBackend},
    fake::{FakeAcquisitionEvent, FakeNetwork, FakeNetworkBuilder, FakeResponse},
    fetch::fetch_http_with_backend,
};
use addressing::{ResourceAddress, ResourceKind as Purpose};
use core_types::ResourceKind;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

mod attachment;

fn request(target: &BrowserUrl, purpose: Purpose, origin: Option<&BrowserUrl>) -> FetchRequest {
    FetchRequest::try_new(
        7,
        ResourceAddress::new(target.clone(), purpose),
        RequestMethod::Get,
        HttpHeaders::new(),
        origin.cloned(),
        origin.map(BrowserUrl::url_origin),
    )
    .unwrap()
}

fn route(
    network: &mut FakeNetworkBuilder,
    target: &BrowserUrl,
    reported: &BrowserUrl,
    status: u16,
    headers: &[(&str, &[u8])],
) {
    let mut fields = HttpHeaders::new();
    for (name, value) in headers {
        fields.append(name, value).unwrap();
    }
    let response = FakeResponse::new(
        status.try_into().unwrap(),
        fields,
        Vec::new(),
        Some(reported.as_str().to_owned()),
    );
    network
        .register_response(target, RequestMethod::Get, response)
        .unwrap();
}

fn run(
    network: &FakeNetwork,
    request: FetchRequest,
    kind: ResourceKind,
    on_head: impl Fn(&AtomicBool) + Send + Sync + 'static,
) -> NetEvent {
    terminal(|cancel, callback| {
        network
            .fetch_stream_observed(
                request,
                kind,
                cancel.clone(),
                callback,
                Arc::new(move |event| match event {
                    FakeAcquisitionEvent::Entered { request, .. } => {
                        assert!(request.headers().values("cookie").next().is_none());
                    }
                    FakeAcquisitionEvent::Returned { .. } => on_head(&cancel),
                }),
            )
            .unwrap();
    })
}

fn terminal(start: impl FnOnce(Arc<AtomicBool>, Arc<dyn Fn(NetEvent) + Send + Sync>)) -> NetEvent {
    let (tx, rx) = mpsc::channel();
    start(
        Arc::new(AtomicBool::new(false)),
        Arc::new(move |event| {
            let _ = tx.send(event);
        }),
    );
    loop {
        let event = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if matches!(event, NetEvent::Done { .. } | NetEvent::Error { .. }) {
            return event;
        }
    }
}

#[test]
fn navigation_processes_each_wire_field_and_repartitions_the_redirect() {
    let source = url(HOST);
    let target = url("https://other.example.test:8443/path/end");
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &source,
        &source,
        302,
        &[
            ("location", target.as_str().as_bytes()),
            ("set-cookie", b"id=first"),
            ("set-cookie", b"bad name=ignored"),
            ("set-cookie", b"id=last"),
            (
                "set-cookie",
                b"expires=1; Expires=Thu, 01 Jan 1970 00:01:00 GMT",
            ),
        ],
    );
    route(
        &mut network,
        &target,
        &target,
        200,
        &[("set-cookie", b"id=destination")],
    );
    let session = session();
    let context = session.capture();
    let request = request(&source, Purpose::Document, None)
        .with_storage_context(context.clone(), StorageRequestContext::TopLevelNavigation)
        .with_cache_mode(CacheMode::NoStore);
    let NetEvent::Done { response, .. } =
        run(&network.build(), request, ResourceKind::Html, |_| {})
    else {
        panic!("expected a completed navigation");
    };
    assert_eq!(response.redirect_chain().len(), 1);
    let jar = context.cookie_jar().lock().unwrap();
    let [first, expires, destination] = jar.cookies.as_slice() else {
        panic!("expected three cookies")
    };
    assert_eq!(first.value, "last");
    assert_eq!(first.path, "/account");
    assert_eq!(first.key, key(&context, &source, &source));
    assert_eq!(
        expires.lifetime,
        Lifetime::Persistent {
            expires_at: NOW + Duration::from_secs(60)
        }
    );
    assert_eq!(destination.value, "destination");
    assert_eq!(destination.path, "/path");
    assert_eq!(destination.key, key(&context, &target, &target));
}

#[test]
fn requires_an_eligible_context_and_matching_wire_provenance() {
    let source = url(HOST);
    let other_path = url("https://shop.example.com/elsewhere");
    let cross_origin = url("https://asset.example.com/style");
    let session = session();
    let storage = session.capture();
    let cases = [
        (&source, &source, None),
        (&source, &other_path, Some(&source)),
        (&cross_origin, &cross_origin, Some(&source)),
    ];
    for (target, reported, origin) in cases {
        let mut network = FakeNetworkBuilder::new();
        route(
            &mut network,
            target,
            reported,
            200,
            &[("set-cookie", b"id=ignored")],
        );
        let mut request = request(target, Purpose::Stylesheet, origin);
        if origin.is_some() {
            request = request
                .with_storage_context(storage.clone(), StorageRequestContext::TopLevelDocument);
        }
        assert!(matches!(
            run(&network.build(), request, ResourceKind::Css, |_| {}),
            NetEvent::Done { .. }
        ));
    }
    assert!(storage.cookie_jar().lock().unwrap().cookies.is_empty());

    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &source,
        &source,
        304,
        &[("set-cookie", b"id=received-on-wire")],
    );
    let request = request(&source, Purpose::Stylesheet, Some(&source))
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelDocument);
    assert!(matches!(
        run(&network.build(), request, ResourceKind::Css, |_| {}),
        NetEvent::Done { .. }
    ));
    assert_eq!(
        storage.cookie_jar().lock().unwrap().cookies[0].value,
        "received-on-wire"
    );
}

#[test]
fn cache_replay_skips_acquisition_and_preserves_cookie_state() {
    let source = url(HOST);
    let session = session();
    let storage = session.capture();
    receive(
        &storage,
        &source,
        &source,
        &[b"id=existing; Path=/unrelated"],
    );
    let request = request(&source, Purpose::Document, None)
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelNavigation);
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &source,
        &source,
        200,
        &[("cache-control", b"max-age=60")],
    );
    assert!(matches!(
        run(
            &network.build(),
            request.clone(),
            ResourceKind::Html,
            |_| {}
        ),
        NetEvent::Done { .. }
    ));
    let NetEvent::Done { response, .. } = run(
        &FakeNetworkBuilder::new().build(),
        request,
        ResourceKind::Html,
        |_| panic!("local replay acquired a wire response"),
    ) else {
        panic!("expected a cached response");
    };
    assert!(response.was_cached());
    let jar = storage.cookie_jar().lock().unwrap();
    assert_eq!(jar.cookies.len(), 1);
    assert_eq!(jar.cookies[0].value, "existing");
}

#[test]
fn conditional_304_stores_cookie_before_the_unconditional_retry() {
    const ETAG: &[u8] = b"\"stale\"";

    struct Revalidation {
        validation: FakeNetwork,
        retry: FakeNetwork,
    }

    impl HttpResponseBackend for Revalidation {
        fn acquire(
            &self,
            request: &FetchRequest,
            kind: ResourceKind,
        ) -> Result<AcquiredHttpResponse, HttpAcquireError> {
            let jar = request
                .storage_context()
                .unwrap()
                .cookie_jar()
                .lock()
                .unwrap();
            let response = if let Some(tag) = request.headers().values("if-none-match").next() {
                assert!(request.headers().values("cookie").next().is_none());
                assert_eq!(tag, ETAG);
                assert!(jar.cookies.is_empty());
                &self.validation
            } else {
                assert_eq!(
                    request.headers().values("cookie").next(),
                    Some(b"id=from-304".as_slice())
                );
                assert_eq!(jar.cookies.len(), 1);
                assert_eq!(jar.cookies[0].value, "from-304");
                &self.retry
            };
            drop(jar);
            response.acquire(request, kind)
        }
    }

    let source = url(HOST);
    let session = session();
    let storage = session.capture();
    let request = request(&source, Purpose::Document, None)
        .with_storage_context(storage, StorageRequestContext::TopLevelNavigation);
    let response = |status, fields: &[(&str, &[u8])]| {
        let mut network = FakeNetworkBuilder::new();
        route(&mut network, &source, &source, status, fields);
        network.build()
    };
    let seed = response(200, &[("cache-control", b"max-age=0"), ("etag", ETAG)]);
    assert!(matches!(
        run(&seed, request.clone(), ResourceKind::Html, |_| {}),
        NetEvent::Done { .. }
    ));
    session.advance_clock(Duration::from_secs(1)).unwrap();

    let backend = Revalidation {
        validation: response(
            304,
            &[("etag", ETAG), ("set-cookie", b"id=from-304; Max-Age=60")],
        ),
        retry: response(200, &[("cache-control", b"max-age=60")]),
    };
    let NetEvent::Done { response, .. } = terminal(|cancel, callback| {
        fetch_http_with_backend(request, ResourceKind::Html, backend, cancel, callback).unwrap();
    }) else {
        panic!("expected a completed unconditional retry");
    };
    assert_eq!(response.status_code(), Some(200));
    assert!(!response.was_cached());
}

#[test]
fn reset_and_cancellation_block_writes_from_an_acquired_head() {
    let source = url(HOST);
    let session = session();
    let storage = session.capture();
    receive(
        &storage,
        &source,
        &source,
        &[
            b"id=old; Path=/old",
            b"persistent=old; Max-Age=60; Path=/old",
        ],
    );
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &source,
        &source,
        200,
        &[("set-cookie", b"id=late")],
    );
    let network = network.build();
    let issue = |context| {
        request(&source, Purpose::Document, None)
            .with_storage_context(context, StorageRequestContext::TopLevelNavigation)
    };
    let retained_session = session.clone();
    assert!(matches!(
        run(
            &network,
            issue(storage.clone()),
            ResourceKind::Html,
            move |_| retained_session.reset()
        ),
        NetEvent::Done { .. }
    ));
    assert!(storage.cookie_jar().lock().unwrap().cookies.is_empty());
    let current = session.capture();
    assert!(current.cookie_jar().lock().unwrap().cookies.is_empty());

    assert!(matches!(
        run(
            &network,
            issue(current.clone()),
            ResourceKind::Html,
            |cancel| cancel.store(true, Ordering::Relaxed)
        ),
        NetEvent::Error {
            error_kind: crate::NetworkErrorKind::Cancelled,
            ..
        }
    ));
    assert!(current.cookie_jar().lock().unwrap().cookies.is_empty());
}

#[test]
fn dropping_the_last_session_owner_retires_the_jar_before_a_late_head() {
    let source = url(HOST);
    let session = session();
    let storage = session.capture();
    let final_owner = session.clone();
    drop(session);
    assert_eq!(
        receive(
            &storage,
            &source,
            &source,
            &[b"id=live; Max-Age=60; Path=/elsewhere"]
        ),
        [CookieDecision::Stored { replaced: false }]
    );

    let request = request(&source, Purpose::Document, None)
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelNavigation);
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &source,
        &source,
        200,
        &[("set-cookie", b"id=late")],
    );
    let owner = Mutex::new(Some(final_owner));
    assert!(matches!(
        run(&network.build(), request, ResourceKind::Html, move |_| {
            drop(owner.lock().unwrap().take().expect("final session owner"));
        }),
        NetEvent::Done { .. }
    ));
    assert!(storage.cookie_jar().lock().unwrap().cookies.is_empty());
}
