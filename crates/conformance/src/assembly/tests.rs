use super::*;
use crate::model::{Execution, IndependentExpectation};
use std::net::{Ipv4Addr, SocketAddrV4};

fn case(id: &str) -> &'static Fixture {
    crate::fixtures::fixture(id)
}

fn input_of(fixture: &Fixture) -> AssemblyInput {
    let FixtureInput::Assembly(input) = fixture.input else {
        panic!("assembly fixture")
    };
    input
}

fn assert_case(id: &str, executions: usize) {
    let fixture = case(id);
    validate_fixture(fixture).unwrap();
    let result = run(input_of(fixture), Instant::now() + INVOCATION).unwrap();
    assert_eq!(result.scenarios.len(), executions);
    let (_, differences) = evaluate(fixture, &result).unwrap();
    assert!(differences.is_empty(), "{id}: {differences:?}");
}

#[test]
fn aj10_case_base_url() {
    assert_case("assembly/base-url", 1);
}

#[test]
fn aj10_case_external_stylesheet() {
    assert_case("assembly/external-stylesheet", 1);
}

#[test]
fn aj10_case_failed_stylesheet() {
    assert_case("assembly/failed-stylesheet", 1);
}

#[test]
fn aj10_case_inert_script() {
    assert_case("assembly/inert-script", 1);
}

#[test]
fn aj10_case_inline_stylesheet() {
    assert_case("assembly/inline-stylesheet", 1);
}

#[test]
fn aj10_case_invalid_css() {
    assert_case("assembly/invalid-css", 1);
}

#[test]
fn aj10_case_malformed_html() {
    assert_case("assembly/malformed-html", 1);
}

#[test]
fn aj10_case_mixed_stylesheets() {
    assert_case("assembly/mixed-stylesheets", 2);
}

#[test]
fn aj10_case_multiple_external_stylesheets() {
    assert_case("assembly/multiple-external-stylesheets", 2);
}

#[test]
fn aj10_case_redirected_document() {
    assert_case("assembly/redirected-document", 1);
}

#[test]
fn aj10_case_redirected_stylesheet() {
    assert_case("assembly/redirected-stylesheet", 1);
}

#[test]
fn aj10_case_simple_document() {
    assert_case("assembly/simple-document", 1);
}

#[test]
fn aj10_case_unsupported_import() {
    assert_case("assembly/unsupported-import", 1);
}

#[test]
fn aj10_case_unsupported_media() {
    assert_case("assembly/unsupported-media", 1);
}

#[test]
fn aj10_rejects_bad_embedded_identity_and_limits() {
    let mut fixture = *case("assembly/simple-document");
    let mut input = input_of(&fixture);
    input.snapshot.sha256 = "wrong";
    fixture.input = FixtureInput::Assembly(input);
    assert_eq!(
        validate_fixture(&fixture).unwrap_err().code,
        "assembly.source"
    );
    let mut storage = STORAGE;
    assert!(add_storage(&mut storage, 1).is_err());
    let mut report = crate::networking::bounds::Buffer::new(4);
    assert!(std::io::Write::write_all(&mut report, b"excess").is_err());
    assert!(report.finish().is_empty());
}

#[test]
fn aj10_validates_catalogue_before_filtering() {
    let mut broken = *case("assembly/simple-document");
    broken.requires_javascript = true;
    let other = case("assembly/base-url");
    assert!(crate::fixtures::select_from(&[*other, broken], None, Some(other.id.0)).is_err());
    let fixture = case("assembly/malformed-html");
    let broken = expectation_with(fixture, |raw| {
        let diag = &mut raw["semantic"]["lifecycle"]["parser_diagnostics"];
        assert!(!diag["entries"].as_array().unwrap().is_empty());
        diag["count"] = serde_json::json!(0);
    });
    let failure =
        crate::fixtures::select_from(&[*other, broken], None, Some(other.id.0)).unwrap_err();
    assert!(
        failure.detail.contains("diagnostic evidence"),
        "{failure:?}"
    );
}

#[test]
fn aj10_rejects_wrong_authority_and_unexpected_route() {
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 49100);
    for value in [
        "http://127.0.0.2:49100/doc",
        "https://127.0.0.1:49100/doc",
        "http://127.0.0.1:49101/doc",
        "http://x@127.0.0.1:49100/doc",
    ] {
        assert!(!execute::owned_url(
            &addressing::BrowserUrl::parse(value).unwrap().url,
            address
        ));
    }
    for value in [
        "//evil.test/x",
        "/a#bad\n",
        "/a\r\nX: y",
        "/a\0",
        "/a#?",
        "file:x",
        "../x",
        "/a\\x",
        "/x#",
    ] {
        assert!(!input::location(value), "{value:?}");
    }
    assert!(input::location("next/page.html#doc"));
    assert!(
        loopback::request_path(
            b"POST /page.html HTTP/1.1\r\nHost: 127.0.0.1:49100\r\n\r\n",
            address
        )
        .is_err()
    );
    assert!(
        loopback::request_path(
            b"GET //other HTTP/1.1\r\nHost: 127.0.0.1:49100\r\n\r\n",
            address
        )
        .is_err()
    );
    assert_eq!(
        loopback::request_path(
            b"GET /page.html HTTP/1.1\r\nHost: 127.0.0.1:49100\r\n\r\n",
            address
        )
        .unwrap(),
        "/page.html"
    );
    let mut count = MESSAGES;
    assert_eq!(
        execute::budget(&mut count).unwrap_err().code,
        "assembly.budget"
    );
}

#[test]
fn aj10_rejects_missing_or_mismatched_terminals() {
    // Serve valid HTML only at the redirect destination, but declare a relative
    // target with no such route. The real worker cannot publish an accepted frame.
    let mut input = input_of(case("assembly/redirected-document"));
    let mut routes = input.routes.to_vec();
    let Reply::Redirect {
        purpose, status, ..
    } = routes[0].reply
    else {
        panic!()
    };
    routes[0].reply = Reply::Redirect {
        purpose,
        status,
        location: "missing.html",
    };
    input.routes = Box::leak(routes.into_boxed_slice());
    let error = run(input, Instant::now() + INVOCATION).unwrap_err();
    assert_eq!(error.primary.as_ref().unwrap().code, "assembly.transport");
    assert!(
        error.detail().contains("network=failed("),
        "{}",
        error.detail()
    );
    assert!(error.detail().contains("hops=1"), "{}", error.detail());
    assert!(
        error
            .cleanup
            .iter()
            .any(|e| e.detail.contains("unknown HTTP route"))
    );
    assert!(!error.unresolved, "{:?}", error.cleanup);
    assert!(
        error.retirement.as_ref().unwrap().browser_cancel_seen,
        "{}",
        error.detail()
    );
    println!("AJ10_UNKNOWN_REDIRECT {}", error.detail());
    execute::terminal_witness(input_of(case("assembly/simple-document")));
}

#[test]
fn aj10_rejects_pending_or_nonaccepted_frame() {
    let input = input_of(case("assembly/mixed-stylesheets"));
    let actual = run(input, Instant::now() + INVOCATION).unwrap();
    assert!(
        actual
            .scenarios
            .iter()
            .all(|row| row.schedule.pending_frame_rejected)
    );
    execute::discarded_frame_witness(input_of(case("assembly/simple-document")));
}

#[test]
fn aj10_rejects_schedule_and_snapshot_divergence() {
    let fixture = case("assembly/mixed-stylesheets");
    let mut actual = run(input_of(fixture), Instant::now() + INVOCATION).unwrap();
    actual.scenarios[1].snapshot.push_str("different");
    assert!(!consistent(
        &actual.semantic,
        &actual.scenarios[0],
        &actual.semantic,
        &actual.scenarios[1]
    ));
    actual.scenarios[1].schedule.css_terminal_order.reverse();
    let (_, differences) = evaluate(fixture, &actual).unwrap();
    assert!(differences.contains(&"schedules") && differences.contains(&"debug_snapshot"));
}

#[test]
fn aj10_rejects_unavailable_or_inconsistent_required_observation() {
    let fixture = case("assembly/simple-document");
    let mut raw = serde_json::to_value(expected(fixture).unwrap()).unwrap();
    raw["semantic"].as_object_mut().unwrap().remove("decode");
    assert!(serde_json::from_value::<ExpectedAssembly>(raw).is_err());
    let mut count = 0;
    assert!(observe::visit(&mut count).is_err());
    let input = input_of(fixture);
    let mut routes = input.routes.to_vec();
    let Reply::Html(source) = routes[0].reply else {
        panic!("expected fixture HTML");
    };
    let html = std::str::from_utf8(source.content)
        .unwrap()
        .replace("target", "other");
    assert_ne!(html.as_bytes(), source.content);
    routes[0].reply = Reply::Html(Embedded {
        content: html.leak().as_bytes(),
        ..source
    });
    let missing = run(
        AssemblyInput {
            routes: routes.leak(),
            ..input
        },
        Instant::now() + INVOCATION,
    )
    .unwrap_err();
    let primary = missing.primary.as_ref().unwrap();
    assert_eq!(
        (primary.code, primary.detail.as_str()),
        ("assembly.observe", "target node missing")
    );
    assert!(!missing.unresolved, "{}", missing.detail());
    println!("AJ10_MISSING_PROJECTION {}", missing.detail());

    let actual = run(input, Instant::now() + INVOCATION).unwrap();
    observe::required_evidence_witness(actual.semantic);
    for malformed in [
        serde_json::json!({"kind":"keyword","value":"none"}),
        serde_json::json!({"kind":"rgba8","value":[17,0,0,128]}),
        serde_json::json!({"kind":"rgba8","value":[0,0,0,0]}),
    ] {
        let broken = expectation_with(fixture, |raw| {
            raw["semantic"]["style"][0]["value"] = malformed
        });
        assert!(validate_fixture(&broken).is_err());
    }
    let broken = expectation_with(fixture, |raw| {
        raw["semantic"]["style"][2]["value"]["value"] = serde_json::json!("flex");
    });
    assert!(validate_fixture(&broken).is_err());
    let linked = case("assembly/external-stylesheet");
    let broken = expectation_with(linked, |raw| {
        let inline =
            serde_json::to_value(expected(case("assembly/inline-stylesheet")).unwrap()).unwrap();
        raw["semantic"]["discovery"]["sheets"][0]["selected"] = serde_json::Value::Null;
        let owner = raw["semantic"]["stylesheets"][0]["owner"].clone();
        raw["semantic"]["stylesheets"][0] = inline["semantic"]["stylesheets"][0].clone();
        raw["semantic"]["stylesheets"][0]["owner"] = owner;
    });
    let failure = validate_fixture(&broken).unwrap_err();
    assert!(
        failure.detail.contains("stylesheet discovery or order"),
        "{failure:?}"
    );
}

#[test]
fn aj10_retires_on_error_timeout_and_unwind() {
    execute::retirement_witness();
}

pub(crate) fn unresolved() -> Execution {
    Execution::AssemblyError(Box::new(execute::unresolved_witness(input_of(case(
        "assembly/simple-document",
    )))))
}

#[test]
fn aj10_unresolved_cleanup_aborts_selection() {
    let mut starts = 0;
    let fixtures = [case("assembly/base-url"), case("assembly/simple-document")];
    let mut output = Vec::new();
    let mut diagnostics = Vec::new();
    let exit = crate::publish_local(
        &fixtures,
        None,
        |_| {
            starts += 1;
            unresolved()
        },
        &mut output,
        &mut diagnostics,
    )
    .unwrap();
    assert_eq!((exit, starts), (2, 1));
    assert!(output.is_empty());
    let diagnostics = String::from_utf8(diagnostics).unwrap();
    assert!(diagnostics.contains("event-channel closure unverified"));
    assert!(
        diagnostics
            .lines()
            .any(|line| line.starts_with("RUN_ERROR ")
                && line.contains("assembly.shutdown")
                && line.contains("case_results=not_published"))
    );
    println!(
        "AJ10_UNRESOLVED local starts={starts} exit={exit} stdout_bytes={} {diagnostics}",
        output.len()
    );
}

pub(crate) fn wrong_expectation() -> Fixture {
    expectation_with(case("assembly/simple-document"), |raw| {
        raw["semantic"]["style"][0]["value"]["value"] = serde_json::json!([17, 0, 0, 255]);
    })
}

fn expectation_with(fixture: &Fixture, modify: impl FnOnce(&mut serde_json::Value)) -> Fixture {
    let mut raw = serde_json::to_value(expected(fixture).unwrap()).unwrap();
    modify(&mut raw);
    let content = Box::leak(serde_json::to_string(&raw).unwrap().into_boxed_str());
    let sha256 = Box::leak(format!("{:x}", Sha256::digest(content.as_bytes())).into_boxed_str());
    Fixture {
        kind: FixtureKind::Runnable {
            checks: Checks::Independent(IndependentExpectation {
                expected: Expected::Assembly(Embedded {
                    source: match fixture.kind {
                        FixtureKind::Runnable {
                            checks:
                                Checks::Independent(IndependentExpectation {
                                    expected: Expected::Assembly(data),
                                    ..
                                }),
                        } => data.source,
                        _ => panic!("test requires an assembly fixture"),
                    },
                    content,
                    sha256,
                }),
                disposition: Expectation::Match,
            }),
        },
        ..*fixture
    }
}

#[test]
fn aj10_wrong_expectation_fails_local_report() {
    let fixture = wrong_expectation();
    validate_fixture(&fixture).unwrap();
    let mut output = Vec::new();
    let mut diagnostics = Vec::new();
    let deadline = Instant::now() + INVOCATION;
    let exit = crate::publish_local(
        &[&fixture],
        None,
        |fixture| crate::run_local_fixture(fixture, deadline),
        &mut output,
        &mut diagnostics,
    )
    .unwrap();
    assert_eq!(exit, 1);
    assert!(diagnostics.is_empty());
    let output = String::from_utf8(output).unwrap();
    assert!(output.starts_with("FAIL assembly/simple-document\n"));
    assert!(output.contains("\"differences\":[\"style\"]"));
    println!(
        "AJ10_WRONG_EXPECTATION local exit={exit} {}",
        output.lines().next().unwrap()
    );
}
