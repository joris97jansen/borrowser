use super::*;
use crate::CredentialsMode;

fn assert_attempts(
    network: &FakeNetwork,
    request: FetchRequest,
    kind: ResourceKind,
    expected: &[Option<&'static str>],
) -> crate::NetworkResponseInfo {
    let attempts = Arc::new(Mutex::new(Vec::new()));
    let observed = attempts.clone();
    let NetEvent::Done { response, .. } = terminal(|cancel, callback| {
        network
            .fetch_stream_observed(
                request,
                kind,
                cancel,
                callback,
                Arc::new(move |event| {
                    if let FakeAcquisitionEvent::Entered { request, .. } = event {
                        let mut fields = request.headers().values("cookie");
                        let value = fields
                            .next()
                            .map(|value| str::from_utf8(value).unwrap().to_owned());
                        assert!(fields.next().is_none(), "one Cookie field per request");
                        observed.lock().unwrap().push(value);
                    }
                }),
            )
            .unwrap();
    }) else {
        panic!("expected a completed fetch");
    };
    let attempts = attempts.lock().unwrap();
    assert_eq!(
        attempts.iter().map(Option::as_deref).collect::<Vec<_>>(),
        expected
    );
    response
}

#[test]
fn credentials_and_schemeful_same_site_are_independent() {
    let top = url(HOST);
    let same_site = url("https://asset.example.com/account/style");
    let cross_site = url("https://cdn.example.net/style");
    let session = session();
    let storage = session.capture();
    let fields = [
        b"default=1; Path=/".as_slice(),
        b"lax=1; Path=/; SameSite=Lax",
        b"strict=1; Path=/; SameSite=Strict; HttpOnly",
        b"none=1; Path=/; SameSite=None; Secure",
    ];
    receive(&storage, &top, &top, &fields);
    receive(&storage, &top, &same_site, &fields);
    receive(&storage, &top, &cross_site, &fields);
    let mut network = FakeNetworkBuilder::new();
    for target in [&top, &same_site, &cross_site] {
        route(
            &mut network,
            target,
            target,
            200,
            &[("set-cookie", b"unexpected=1")],
        );
    }
    let network = network.build();
    let all = Some("default=1; lax=1; none=1; strict=1");
    let cases = [
        (&top, CredentialsMode::Omit, None),
        (&same_site, CredentialsMode::SameOrigin, None),
        (&same_site, CredentialsMode::Include, all),
        (&cross_site, CredentialsMode::Include, Some("none=1")),
    ];
    for (target, mode, expected) in cases {
        let issued = request(target, Purpose::Stylesheet, Some(&top))
            .with_storage_context(storage.clone(), StorageRequestContext::TopLevelDocument)
            .with_credentials_mode(mode);
        assert_attempts(&network, issued, ResourceKind::Css, &[expected]);
    }
    assert_eq!(storage.cookie_jar().lock().unwrap().cookies.len(), 12);

    let issued = request(&top, Purpose::Stylesheet, Some(&top))
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelDocument);
    assert_eq!(issued.credentials_mode(), CredentialsMode::SameOrigin);
    assert_attempts(&network, issued, ResourceKind::Css, &[all]);
    assert_eq!(storage.cookie_jar().lock().unwrap().cookies.len(), 13);

    // Neither Include without context nor a different top-level partition can
    // use the cookie set selected for the first document.
    let issued = request(&same_site, Purpose::Stylesheet, Some(&cross_site))
        .with_credentials_mode(CredentialsMode::Include);
    assert_attempts(&network, issued.clone(), ResourceKind::Css, &[None]);
    assert_attempts(
        &network,
        issued.with_storage_context(storage, StorageRequestContext::TopLevelDocument),
        ResourceKind::Css,
        &[None],
    );
}

#[test]
fn document_link_and_get_form_select_against_their_initiator() {
    let target = url(HOST);
    let same_site = url("https://accounts.example.com:8443/");
    let different_scheme = url("http://accounts.example.com/");
    let distinct_root = url("https://accounts.example.com./");
    let cross_site = url("https://example.net/");
    let session = session();
    let storage = session.capture();
    receive(
        &storage,
        &target,
        &target,
        &[
            b"default=1",
            b"lax=1; SameSite=Lax",
            b"strict=1; SameSite=Strict",
        ],
    );
    let mut network = FakeNetworkBuilder::new();
    route(&mut network, &target, &target, 200, &[]);
    let network = network.build();
    let all = Some("default=1; lax=1; strict=1");
    let lax = Some("default=1; lax=1");
    for (purpose, origin, context, expected) in [
        (
            Purpose::Document,
            None,
            StorageRequestContext::TopLevelNavigation,
            all,
        ),
        (
            Purpose::Document,
            None,
            StorageRequestContext::TopLevelHistoryNavigation,
            lax,
        ),
        (
            Purpose::Hyperlink,
            Some(&cross_site),
            StorageRequestContext::TopLevelNavigation,
            lax,
        ),
        (
            Purpose::FormAction,
            Some(&same_site),
            StorageRequestContext::TopLevelNavigation,
            all,
        ),
        (
            Purpose::FormAction,
            Some(&different_scheme),
            StorageRequestContext::TopLevelNavigation,
            lax,
        ),
        (
            Purpose::Hyperlink,
            Some(&distinct_root),
            StorageRequestContext::TopLevelNavigation,
            lax,
        ),
    ] {
        let issued =
            request(&target, purpose, origin).with_storage_context(storage.clone(), context);
        assert_eq!(issued.credentials_mode(), CredentialsMode::Include);
        assert_attempts(&network, issued, ResourceKind::Html, &[expected]);
    }
}

#[test]
fn redirects_reselect_from_each_partition_and_keep_cross_site_history() {
    let start = url("https://shop.example.com/account/start");
    let external = url("https://identity.example.net/auth");
    let end = url("https://shop.example.com/account/end");
    let session = session();
    let storage = session.capture();
    receive(
        &storage,
        &start,
        &start,
        &[b"strict=start; SameSite=Strict"],
    );
    receive(
        &storage,
        &external,
        &external,
        &[b"lax=external; SameSite=Lax"],
    );
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &start,
        &start,
        302,
        &[
            ("location", external.as_str().as_bytes()),
            ("set-cookie", b"new=from-redirect"),
        ],
    );
    route(
        &mut network,
        &external,
        &external,
        302,
        &[("location", end.as_str().as_bytes())],
    );
    route(&mut network, &end, &end, 200, &[]);
    let network = network.build();
    let issued = request(&start, Purpose::Hyperlink, Some(&start))
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelNavigation);
    let response = assert_attempts(
        &network,
        issued.clone(),
        ResourceKind::Html,
        &[
            Some("strict=start"),
            Some("lax=external"),
            Some("new=from-redirect"),
        ],
    );
    assert_eq!(response.redirect_chain().len(), 2);

    assert_attempts(
        &network,
        issued.with_credentials_mode(CredentialsMode::SameOrigin),
        ResourceKind::Html,
        &[
            Some("new=from-redirect; strict=start"),
            None,
            Some("new=from-redirect"),
        ],
    );

    session.reset();
    let stale = request(&end, Purpose::Document, None)
        .with_storage_context(storage, StorageRequestContext::TopLevelNavigation);
    assert_attempts(&network, stale, ResourceKind::Html, &[None]);
}

#[test]
fn cookie_bearing_attempts_bypass_cache_reads_and_writes() {
    let target = url(HOST);
    let session = session();
    let storage = session.capture();
    let issued = request(&target, Purpose::Document, None)
        .with_storage_context(storage.clone(), StorageRequestContext::TopLevelNavigation);
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &target,
        &target,
        200,
        &[("cache-control", b"max-age=60")],
    );
    assert_attempts(
        &network.build(),
        issued.clone(),
        ResourceKind::Html,
        &[None],
    );

    receive(&storage, &target, &target, &[b"session=private"]);
    let mut network = FakeNetworkBuilder::new();
    route(
        &mut network,
        &target,
        &target,
        200,
        &[("cache-control", b"max-age=120")],
    );
    let credentialed = assert_attempts(
        &network.build(),
        issued.clone().with_cache_mode(CacheMode::ForceCache),
        ResourceKind::Html,
        &[Some("session=private")],
    );
    assert_eq!(
        credentialed.headers().values("cache-control").next(),
        Some(b"max-age=120".as_slice())
    );
    assert!(!credentialed.was_cached());

    let anonymous = assert_attempts(
        &FakeNetworkBuilder::new().build(),
        issued.with_credentials_mode(CredentialsMode::Omit),
        ResourceKind::Html,
        &[],
    );
    assert_eq!(
        anonymous.headers().values("cache-control").next(),
        Some(b"max-age=60".as_slice())
    );
    assert!(anonymous.was_cached());
}
