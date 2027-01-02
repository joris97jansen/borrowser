use super::support::request;
use crate::{
    FetchRequest, HttpHeaders, RequestAdmissionError, RequestMethod, backend::build_http_request,
};
use core_types::ResourceKind;
use std::sync::{Arc, atomic::AtomicBool};

#[test]
fn ai2_pinned_ureq_repeated_fields_have_name_dependent_behavior() {
    let repeated = ureq::get("http://example.invalid/")
        .set("X-Forwarded-For", "one")
        .set("X-Forwarded-For", "two");
    assert_eq!(repeated.all("x-forwarded-for"), ["one", "two"]);
    for name in ["accept", "Accept", "accept-language", "Accept-Language"] {
        let r = ureq::get("http://example.invalid/")
            .set(name, "one")
            .set(name, "two");
        assert_eq!(r.all(name), ["two"]);
    }
    let mixed = ureq::get("http://example.invalid/")
        .set("Accept", "one")
        .set("accept", "two");
    assert_eq!(mixed.all("accept"), ["one", "two"]); // not an adapter workaround
    assert_eq!(
        ureq::get("http://example.invalid/")
            .set("accept", " one\t")
            .all("accept"),
        ["one"]
    );
}

#[test]
fn ai2_adapter_preserves_admitted_fields_and_complete_correlation_url_without_io() {
    let original = request(
        "https://example.invalid/a?x=1&x=2#fragment",
        ResourceKind::Image,
    );
    let mut fields = HttpHeaders::new();
    fields.append("Accept-Language", b"en").unwrap();
    fields.append("Accept", b"image/png").unwrap();
    let r = FetchRequest::try_new(
        1,
        original.address().clone(),
        RequestMethod::Get,
        fields,
        None,
        None,
    )
    .unwrap();
    let built = build_http_request(&ureq::AgentBuilder::new().build(), &r, ResourceKind::Image);
    assert_eq!(built.method(), "GET");
    assert_eq!(built.url(), "https://example.invalid/a?x=1&x=2#fragment");
    assert_eq!(built.header_names(), ["accept-language", "accept"]);
    assert_eq!(built.all("accept-language"), ["en"]);
    assert_eq!(built.all("accept"), ["image/png"]);
    assert_eq!(
        r.transport_target().as_str(),
        "https://example.invalid/a?x=1&x=2"
    );
    let next = r
        .for_redirect(
            addressing::BrowserUrl::parse("https://next.invalid/b?y=2#new")
                .unwrap()
                .url,
        )
        .unwrap();
    let built = build_http_request(
        &ureq::AgentBuilder::new().build(),
        &next,
        ResourceKind::Image,
    );
    assert_eq!(built.url(), "https://next.invalid/b?y=2#new");
    assert_eq!(
        next.legacy_issued_url(ResourceKind::Image).unwrap(),
        r.original_url().as_str()
    );
    assert_eq!(next.headers(), r.headers());
    assert_eq!(
        next.transport_target().as_str(),
        "https://next.invalid/b?y=2"
    );
}

#[test]
fn ai2_backend_defaults_are_separate_from_fetch_fields_without_network_io() {
    struct Intercept;
    impl ureq::Middleware for Intercept {
        fn handle(
            &self,
            r: ureq::Request,
            _: ureq::MiddlewareNext<'_>,
        ) -> Result<ureq::Response, ureq::Error> {
            assert_eq!(r.all("accept"), ["*/*"]);
            // AI5 disables ureq's automatic decoding/default header. The real
            // acquisition backend now advertises shared gzip support itself.
            assert!(!r.has("accept-encoding"));
            assert!(!r.has("user-agent")); // generated later by the wire serializer
            ureq::Response::new(200, "OK", "")
        }
    }
    let agent = ureq::AgentBuilder::new()
        .user_agent("Borrowser/test")
        .middleware(Intercept)
        .build();
    assert!(format!("{agent:?}").contains("Borrowser/test"));
    let raw = agent.get("http://example.invalid/");
    assert!(!raw.has("accept"));
    assert!(!raw.has("accept-encoding"));
    let r = request("http://example.invalid/", ResourceKind::Html);
    // Test-only interceptor returns a synthetic response without calling next.
    build_http_request(&agent, &r, ResourceKind::Html)
        .call()
        .unwrap();
}

#[test]
fn ai2_mismatched_route_returns_before_worker_or_callback() {
    let (tx, rx) = std::sync::mpsc::channel();
    let result = crate::fetch_stream(
        request("https://example.invalid/", ResourceKind::Css),
        ResourceKind::Html,
        Arc::new(AtomicBool::new(false)),
        Arc::new(move |_| {
            tx.send(()).unwrap();
        }),
    );
    assert_eq!(
        result,
        Err(RequestAdmissionError::IncompatibleExecutionRoute)
    );
    assert_eq!(rx.recv(), Err(std::sync::mpsc::RecvError));
}

#[test]
fn at10_request_head_budget_charges_target_and_generated_fields() {
    use super::{
        ai5_support::{WireReply, WireServer},
        support::{collect_fetch, collect_fetch_error},
    };
    use crate::{HttpClientPolicy, NetworkErrorKind, ResourceLimitKind};

    let server = WireServer::spawn(false, |_, _| {
        WireReply::close(b"HTTP/1.1 204 No Content\r\n\r\n")
    });
    let base = server.url("");
    let authority = base.strip_prefix("http://").unwrap();
    let policy = HttpClientPolicy {
        user_agent: "AT10/test".into(),
        ..HttpClientPolicy::default()
    };
    let fixed = format!(
        "GET /? HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: AT10/test\r\naccept: */*\r\nAccept-Encoding: gzip\r\n\r\n"
    );
    let query = "x".repeat(64 * 1024 - fixed.len());
    let target = format!("{base}/?{query}");
    let exact = collect_fetch(
        format!("{target}#fragment"),
        ResourceKind::Html,
        policy.clone(),
    );
    assert_eq!(exact.start.response.status_code(), Some(204));
    let failure = collect_fetch_error(format!("{target}x"), ResourceKind::Html, policy);
    assert_eq!(
        failure.error_kind,
        NetworkErrorKind::ResourceLimit(ResourceLimitKind::RequestHead)
    );
    assert!(failure.response.is_none());
    assert!(failure.body.is_none());

    let observed = server.finish();
    let [hit] = observed.as_slice() else {
        panic!("expected exactly one wire request");
    };
    assert_eq!(hit.request.path, format!("/?{query}"));
    assert_eq!(hit.request.header("host"), Some(authority));
    assert_eq!(hit.request.header("user-agent"), Some("AT10/test"));
    assert_eq!(hit.request.header("accept-encoding"), Some("gzip"));
}

#[test]
fn at10_user_agent_is_checked_before_opening_a_connection() {
    use super::support::collect_fetch_error;
    use crate::{HttpClientPolicy, NetworkErrorKind, ResourceLimitKind};
    use std::{io::ErrorKind, net::TcpListener};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    for (user_agent, expected) in [
        (
            "Borrowser/PRIVATE\r\n".to_owned(),
            NetworkErrorKind::InvalidRequestHeader,
        ),
        (
            "a".repeat(8193),
            NetworkErrorKind::ResourceLimit(ResourceLimitKind::RequestHead),
        ),
    ] {
        let failure = collect_fetch_error(
            url.clone(),
            ResourceKind::Html,
            HttpClientPolicy {
                user_agent,
                ..HttpClientPolicy::default()
            },
        );
        assert_eq!(failure.error_kind, expected);
        assert!(!failure.error.contains("PRIVATE"));
        assert!(failure.response.is_none());
        assert!(failure.body.is_none());
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    }
}

#[test]
fn at10_request_field_count_includes_backend_defaults() {
    use super::ai5_support::{WireReply, WireServer};
    use crate::{NetworkErrorKind, ResourceLimitKind, backend::backend_failure};

    let server = WireServer::spawn(false, |_, _| {
        WireReply::close(b"HTTP/1.1 204 No Content\r\n\r\n")
    });
    let mut request = ureq::get(&server.url("/"));
    for _ in 0..61 {
        request = request.set("X-Repeat", "value");
    }
    assert_eq!(request.clone().call().unwrap().status(), 204);
    let error = request.set("X-Repeat", "value").call().unwrap_err();
    assert_eq!(
        backend_failure(&error).0,
        NetworkErrorKind::ResourceLimit(ResourceLimitKind::RequestHeaderCount)
    );
    let observed = server.finish();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].request.headers.len(), 64);
}
