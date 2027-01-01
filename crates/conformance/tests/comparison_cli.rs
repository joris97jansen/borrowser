#[path = "support/ag7.rs"]
mod ag7;
use serde_json::{Value, json};
use std::process::Command;

fn authored_numbers(kind: &str, expected: &Value) -> Value {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("numeric.fixture.json"),
        serde_json::to_vec(&json!({"id":"test/numeric",
            "expected":{"kind":kind,"path":"numeric.expected.json"}}))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(
        temp.path().join("numeric.expected.json"),
        serde_json::to_vec(expected).unwrap(),
    )
    .unwrap();
    ag7::declarations(temp.path())["test/numeric"]["authored_expected"].clone()
}

fn authored_projection(projection: Value) -> Value {
    authored_numbers("projection", &projection)
}

fn font_projection(value: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"dom":{"state":"not_requested"},"styles":[{
        "target":"probe","property":"font-size","value":{"state":"observed","value":{
            "state":"present","value":{"kind":"css_px","value":value}}}}],
        "layout":{"state":"not_requested"},"canvas":{"state":"not_requested"}})
}

#[test]
fn ag7_authored_integer_css_pixels_accept_typed_decimal() {
    let authored = font_projection(serde_json::json!(20));
    let observed = font_projection(serde_json::json!(20.0));
    // Demonstrate why raw JSON equality is not AG5 typed numeric equality.
    assert_ne!(authored, observed);
    assert_eq!(authored_projection(authored), observed);
}

#[test]
fn ag7_authored_decimal_css_pixels_and_real_differences() {
    let expected = authored_projection(font_projection(serde_json::json!(20.0)));
    assert_eq!(expected, font_projection(serde_json::json!(20.0)));
    assert_ne!(expected, font_projection(serde_json::json!(21.0)));
    // Exact equality, including differences far smaller than a CSS pixel.
    assert_ne!(
        expected,
        font_projection(serde_json::json!(20.000000000000004))
    );
}

fn layout_projection(rect: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"dom":{"state":"not_requested"},"styles":[],
        "layout":{"state":"observed","value":[{"target":"probe",
            "value":{"state":"present","value":[rect]}}]},
        "canvas":{"state":"not_requested"}})
}

#[test]
fn ag7_authored_layout_coordinates_use_exact_typed_numbers() {
    use serde_json::json;
    let observed = layout_projection(json!({"left":0.0,"top":20.0,"right":40.0,"bottom":60.0}));
    for rect in [
        json!({"left":0,"top":20,"right":40,"bottom":60}),
        json!({"left":0.0,"top":20.0,"right":40.0,"bottom":60.0}),
    ] {
        let expected = authored_projection(layout_projection(rect));
        assert_eq!(expected, observed);
        for edge in ["left", "top", "right", "bottom"] {
            let mut different = observed.clone();
            different["layout"]["value"][0]["value"]["value"][0][edge] = json!(21.0);
            assert_ne!(expected, different, "{edge}");
        }
    }
}

#[test]
fn ag7_numeric_decoding_preserves_kinds_colors_and_correspondence() {
    use serde_json::json;
    let valid = font_projection(json!(20.0));
    for wrong in [
        json!({"kind":"keyword","value":"20"}),
        json!({"kind":"rgba8","value":[20,0,0,255]}),
    ] {
        let mut authored = font_projection(json!(20));
        authored["styles"][0]["value"]["value"]["value"] = wrong;
        assert_ne!(authored_projection(authored), valid);
    }
    let mut color = valid.clone();
    color["styles"][0]["property"] = json!("background-color");
    color["styles"][0]["value"]["value"]["value"] = json!({"kind":"rgba8","value":[20,0,0,255]});
    assert_eq!(authored_projection(color.clone()), color);
    for invalid in [
        json!({"kind":"css_px","value":20}),
        json!({"kind":"keyword","value":"red"}),
        json!({"kind":"rgba8","value":[20.0,0,0,255]}),
        json!({"kind":"rgba8","value":[256,0,0,255]}),
        json!({"kind":"rgba8","value":[20,0,0,128]}),
        json!({"kind":"rgba8","value":[20,0,0,0]}),
    ] {
        let mut authored = color.clone();
        authored["styles"][0]["value"]["value"]["value"] = invalid;
        assert_ne!(authored_projection(authored), color);
    }
    for pointer in [
        "/styles/0/target",
        "/styles/0/property",
        "/styles/0/value/state",
        "/dom/state",
    ] {
        let mut authored = valid.clone();
        *authored.pointer_mut(pointer).unwrap() = json!("changed");
        assert_ne!(authored_projection(authored), valid);
    }
    let mut ordered = valid.clone();
    ordered["styles"]
        .as_array_mut()
        .unwrap()
        .push(color["styles"][0].clone());
    let mut reversed = ordered.clone();
    reversed["styles"].as_array_mut().unwrap().reverse();
    assert_ne!(authored_projection(reversed), ordered);
    let mut extra = valid.clone();
    extra["styles"][0]["extra"] = json!(20);
    assert_ne!(authored_projection(extra), valid);
}

#[test]
fn ag7_numeric_decoding_rejects_malformed_numbers() {
    use serde_json::json;
    for invalid in [json!("20"), json!(null), json!(true), json!([20])] {
        assert!(
            std::panic::catch_unwind(|| authored_projection(font_projection(invalid.clone())))
                .is_err()
        );
        assert!(
            std::panic::catch_unwind(|| authored_projection(layout_projection(
                json!({"left":0,"top":0,"right":invalid,"bottom":20})
            )))
            .is_err()
        );
    }
}

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"));
    command.arg("--compare");
    command
}

#[test]
fn comparison_configuration_errors_publish_nothing() {
    for args in [
        vec![],
        vec!["unknown"],
        vec!["canvas/root", "canvas/cascade"],
        vec!["--chromium-executable"],
        vec!["--unexpected"],
        vec!["--chromium-executable", "/nonexistent/borrowser-cft"],
    ] {
        let output = command()
            .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).starts_with("ERROR "));
    }
}

fn output_with_closed_stderr(mut command: Command) -> std::process::Output {
    let (reader, writer) = std::io::pipe().unwrap();
    // Close the only reader before spawning: the child can never successfully
    // write a diagnostic. No parent/child closure race or global signal change.
    drop(reader);
    command.stderr(writer).output().unwrap()
}

#[test]
fn comparison_closed_stderr_preserves_exit_two() {
    let mut command = command();
    command
        .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
        .arg("unknown");
    let output = output_with_closed_stderr(command);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_closed_stderr_preserves_exit_two() {
    use std::os::unix::ffi::OsStringExt;
    let invalid = std::ffi::OsString::from_vec(vec![0xff]);
    let mut command = command();
    command.arg(invalid);
    let writable = command.output().unwrap();
    assert_eq!(writable.status.code(), Some(2));
    assert!(writable.stdout.is_empty());
    assert_eq!(
        writable.stderr,
        b"ERROR command: test identity must be UTF-8\nRUN_ERROR scope=invocation errors=1 origin=harness code=command case_results=not_published\n"
    );
    let failed = output_with_closed_stderr(command);
    assert_eq!(failed.status.code(), Some(2));
    assert!(failed.stdout.is_empty());
}

#[test]
#[ignore = "requires BORROWSER_CHROMIUM_EXECUTABLE naming the pinned real browser"]
fn real_chromium_combined_cli_is_stable_and_selects_exactly() {
    let executable = std::env::var_os("BORROWSER_CHROMIUM_EXECUTABLE")
        .expect("explicit combined test requires Chromium");
    for selection in [Some("canvas/cascade"), None] {
        let mut previous = None;
        for iteration in 0..3 {
            let mut command = command();
            if iteration == 0 {
                // Explicit executable wins over an unusable environment value.
                command
                    .env(
                        "BORROWSER_CHROMIUM_EXECUTABLE",
                        "/nonexistent/borrowser-cft",
                    )
                    .arg("--chromium-executable")
                    .arg(&executable);
            }
            if let Some(id) = selection {
                command.arg(id);
            }
            let output = command.output().unwrap();
            assert_eq!(
                output.status.code(),
                Some(if selection.is_some() { 0 } else { 1 }),
                "selection={selection:?} iteration={iteration} status={} stdout={} stderr={}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            if selection.is_some() {
                assert!(output.stderr.is_empty());
            } else {
                ag7::assert_structural_fetch_diagnostics(&output.stderr);
            }
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
            assert_eq!(
                report["environment"]["phases"]["value"]["sample_pixel"],
                serde_json::json!([32, 32])
            );
            let cases = report["cases"].as_array().unwrap();
            let expected: &[(&str, [u8; 3])] = if selection.is_some() {
                &[("canvas/cascade", [52, 86, 120])]
            } else {
                &[
                    ("canvas/root", [18, 52, 86]),
                    ("canvas/cascade", [52, 86, 120]),
                ]
            };
            assert!(!cases.is_empty());
            if selection.is_some() {
                assert_eq!(cases.len(), 1);
            }
            assert!(
                cases
                    .windows(2)
                    .all(|pair| pair[0]["test_id"].as_str().unwrap()
                        < pair[1]["test_id"].as_str().unwrap())
            );
            if selection.is_none() {
                assert_general_catalogue(&report, output.status.code().unwrap());
            } else {
                assert_eq!(report["summary"]["different_fields"], 0);
                assert!(
                    cases
                        .iter()
                        .all(|c| c["status"] == "equal_for_requested_scope")
                );
            }
            let ids: &[&str] = if selection.is_some() {
                &["canvas/cascade"]
            } else {
                &[
                    "canvas/root",
                    "canvas/cascade",
                    "dom/structure",
                    "dom/template-namespaces",
                    "style/cascade-inheritance",
                    "layout/block-boxes",
                ]
            };
            let mut baseline_fields = 0;
            for id in ids {
                let case = cases.iter().find(|c| c["test_id"] == *id).unwrap();
                assert_eq!(case["borrowser_expectation"]["status"], "PASS");
                let fields = case["fields"].as_array().unwrap();
                baseline_fields += fields.len();
                assert_eq!(
                    fields
                        .iter()
                        .map(|f| f["id"].as_str().unwrap())
                        .collect::<Vec<_>>(),
                    expected_profile_fields(id)
                );
                assert!(fields.iter().all(|f| f["status"] == "equal"));
            }
            assert_eq!(baseline_fields, if selection.is_some() { 1 } else { 34 });
            for (id, color) in expected {
                let case = cases.iter().find(|c| c["test_id"] == *id).unwrap();
                for engine in ["borrowser", "chromium"] {
                    assert_eq!(
                        case["captures"][engine]["canvas_color_rgb8"],
                        serde_json::json!(color)
                    );
                    assert_eq!(case["fields"][0][engine], serde_json::json!(color));
                }
                assert_eq!(
                    case["captures"]["chromium"]["browser"]["capture_profile"],
                    "ag7-static-references-v1"
                );
                assert_eq!(case["fields"][0]["status"], "equal");
                assert_eq!(case["borrowser_expectation"]["status"], "PASS");
            }
            if let Some(previous) = previous {
                assert_eq!(output.stdout, previous);
            }
            previous = Some(output.stdout);
        }
    }
}

fn expected_profile_fields(id: &str) -> Vec<String> {
    match id {
        "canvas/root" | "canvas/cascade" => vec!["canvas_color_rgb8".into()],
        "dom/structure" | "dom/template-namespaces" => vec!["dom".into()],
        "style/cascade-inheritance" => ["parent", "child", "hidden"]
            .into_iter()
            .flat_map(|id| {
                ["color", "background-color", "font-size", "display"]
                    .map(|p| format!("style:#{id}/{p}"))
            })
            .collect(),
        "layout/block-boxes" => ["container", "child", "sibling", "hidden", "zero", "missing"]
            .into_iter()
            .flat_map(|id| {
                if matches!(id, "hidden" | "missing") {
                    vec![format!("layout:#{id}/boxes")]
                } else {
                    ["left", "top", "right", "bottom"]
                        .map(|edge| format!("layout:#{id}/border-box[0]/{edge}"))
                        .to_vec()
                }
            })
            .collect(),
        _ => panic!("unexpected profile fixture {id}"),
    }
}

#[test]
fn acceptance_rejects_an_additional_unrelated_difference_even_with_exit_one() {
    use serde_json::json;
    let field = || json!({"id":"style:#p6/background-color","status":"different"});
    let mut report = json!({"cases":ag7::RGB.map(|id|json!({"test_id":id,"fields":[field()],"reference_document":{"fields":[field()]}})),"summary":{"different_fields":4,"equal_fields":36},"exit":1});
    ag7::assert_exact_difference_set(&report);
    report["cases"].as_array_mut().unwrap().push(json!({"test_id":"canvas/cascade","fields":[{"id":"canvas_color_rgb8","status":"different","borrowser":[52,86,120],"chromium":[52,86,121],"channels":[{"channel":"red","status":"equal"},{"channel":"green","status":"equal"},{"channel":"blue","status":"different"}]}],"reference_document":null}));
    report["summary"]["different_fields"] = json!(5);
    report["summary"]["equal_fields"] = json!(35);
    assert_eq!(report["exit"], 1);
    assert!(std::panic::catch_unwind(|| ag7::assert_exact_difference_set(&report)).is_err());
}

#[test]
#[ignore = "requires pinned Chromium; each selected comparison is a fresh process"]
fn real_chromium_ag7_scoped_relationships() {
    for (id, expected_exit) in ag7::RGB
        .into_iter()
        .map(|id| (id, 1))
        .chain([(ag7::LOCAL, 0)])
        .chain(ag7::EXCLUDED.into_iter().map(|id| (id, 3)))
    {
        let output = command().arg(id).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected_exit),
            "{id}: status={} stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            output.stderr.is_empty(),
            "{id}: status={} stdout={} stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["cases"].as_array().unwrap().len(), 1);
        assert_eq!(report["cases"][0]["test_id"], id);
        assert_eq!(
            report["summary"]["executed_documents"],
            if expected_exit == 3 { 0 } else { 2 }
        );
        assert_eq!(
            report["summary"]["different_fields"],
            if expected_exit == 1 { 2 } else { 0 }
        );
        eprintln!(
            "AG7 selected {id}: exit={expected_exit} summary={}",
            report["summary"]
        );
    }
    let output = command().output().unwrap();
    ag7::assert_structural_fetch_diagnostics(&output.stderr);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_general_catalogue(&report, output.status.code().unwrap());
}

fn assert_general_catalogue(report: &serde_json::Value, exit: i32) {
    let identity = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .arg("--ag4-artifact-info")
        .output()
        .unwrap();
    assert!(identity.status.success());
    let identity: serde_json::Value = serde_json::from_slice(&identity.stdout).unwrap();
    let authored =
        ag7::declarations(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures"));
    ag7::assert_catalogue(report, exit, &identity["fixtures"], &authored);
}

#[test]
fn ag8_explicit_comparison_distinguishes_selection_and_capture_errors() {
    for (args, origin) in [
        (vec!["--suite", "ci", "wpt/rgb-alias-p6"], "harness"),
        (
            vec![
                "--suite",
                "ci",
                "--chromium-executable",
                "/nonexistent/borrowser-cft",
            ],
            "chromium",
        ),
    ] {
        let output = command()
            .args(args)
            .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains(&format!(
            "RUN_ERROR scope=invocation errors=1 origin={origin}"
        )));
        assert!(text.contains("case_results=not_published"));
        assert!(!text.contains("UNSUPPORTED"));
        assert!(!text.contains("SKIP"));
    }
    // Explicit exclusion does not enter a capture path, but remains incomplete.
    let output = command()
        .args(["--suite", "extended", "wpt/unsupported/testdriver"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
    assert_eq!(report["summary"]["borrowser_cases"]["unsupported"], 1);
    assert_eq!(report["summary"]["executed_documents"], 0);
}

#[test]
#[ignore = "requires supported native Linux x86-64 and pinned Chromium; independent CLI processes"]
fn ag8_real_chromium_suites_are_stable() {
    // The production platform gate rejects unsupported hosts before capture;
    // the exact exit-0 assertion below cannot accept that as qualification.
    std::env::var_os("BORROWSER_CHROMIUM_EXECUTABLE").expect("pinned browser required");
    let elsewhere = tempfile::tempdir().unwrap();
    for (suite, exit, cases, documents) in [("ci", 0, 7, 8), ("extended", 1, 11, 12)] {
        let mut previous = None;
        for _ in 0..2 {
            let output = command()
                .args(["--suite", suite])
                .current_dir(elsewhere.path())
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(exit),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.stderr.is_empty());
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
            assert_eq!(report["selection"]["suite"], suite);
            assert_eq!(report["cases"].as_array().unwrap().len(), cases);
            assert_eq!(report["summary"]["executed_documents"], documents);
            assert_eq!(report["summary"]["borrowser_cases"]["passed"], 7);
            for key in [
                "failed",
                "expected_failed",
                "unexpected_passed",
                "errored",
                "skipped",
            ] {
                assert_eq!(report["summary"]["borrowser_cases"][key], 0);
            }
            if suite == "extended" {
                ag7::assert_initial_cases(&report);
                ag7::assert_initial_summary(&report);
            } else {
                assert_eq!(report["summary"]["different_fields"], 0);
                assert_eq!(report["summary"]["incomplete_cases"], 0);
                assert_eq!(report["summary"]["borrowser_relationships_satisfied"], 1);
                assert_eq!(report["summary"]["chromium_relationships_satisfied"], 1);
            }
            if let Some(previous) = previous {
                assert_eq!(output.stdout, previous);
            }
            previous = Some(output.stdout);
        }
    }
}

#[test]
fn ah9_local_only_comparison_is_explicit_and_does_not_launch_a_backend() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .args(["--compare", "--suite", "addressing"])
        .env(
            "BORROWSER_CHROMIUM_EXECUTABLE",
            "/unavailable/ah9-must-not-launch",
        )
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
    let cases = report["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 24);
    for case in cases {
        assert_eq!(case["borrowser_status"], "UNSUPPORTED");
        assert_eq!(case["status"], "incomplete");
        assert!(case["captures"].is_null());
        assert!(case["descriptor"].is_null());
        assert!(case["borrowser_expectation"].is_null());
        assert_eq!(case["coverage"]["classification"], "unsupported");
        assert!(!case["coverage"]["reason"].as_str().unwrap().is_empty());
    }
    let local = std::process::Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .args(["--suite", "addressing", "addressing/scheme-capabilities"])
        .env(
            "BORROWSER_CHROMIUM_EXECUTABLE",
            "/unavailable/ah9-must-not-launch",
        )
        .output()
        .unwrap();
    assert_eq!(local.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&local.stdout).starts_with("PASS addressing/scheme-capabilities\n")
    );
}

#[test]
fn ai9_local_assertions_and_comparison_coverage_are_separate_without_backend_configuration() {
    let output = command()
        .args(["--suite", "networking"])
        .env("BORROWSER_CHROMIUM_EXECUTABLE", "/must/not/launch")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
    assert_eq!(report["environment"]["phases"]["state"], "inapplicable");
    assert_eq!(report["summary"]["executed_documents"], 0);
    assert_eq!(report["summary"]["equal_fields"], 0);
    assert_eq!(report["summary"]["different_fields"], 0);
    assert_eq!(report["summary"]["borrowser_cases"]["passed"], 16);
    assert_eq!(
        report["summary"]["groups"]["networking/fetch"]["passed"],
        16
    );
    assert_eq!(
        report["summary"]["groups"]["networking/fetch"]["unsupported"],
        2
    );
    for case in report["cases"].as_array().unwrap() {
        assert_eq!(case["status"], "incomplete");
        assert!(case["descriptor"].is_null());
        assert_eq!(case["fields"].as_array().unwrap().len(), 0);
        if case["borrowser_status"] == "PASS" {
            assert_eq!(case["borrowser_expectation"]["status"], "PASS");
            assert!(case["local_observations"]["rows"].is_array());
            assert_eq!(case["coverage"]["chromium"]["state"], "unsupported");
        }
    }
}

#[test]
fn aj10_assembly_comparison_reports_unsupported_chromium() {
    let authored = ag7::declarations(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/assembly"),
    );
    let result = command()
        .args(["--suite", "assembly"])
        .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
    assert_eq!(
        report["summary"]["groups"]["assembly/static-page"]["passed"],
        14
    );
    assert_eq!(report["summary"]["executed_documents"], 0);
    let cases = report["cases"].as_array().unwrap();
    assert_eq!(authored.len(), 14);
    assert!(
        cases
            .iter()
            .map(|case| case["test_id"].as_str().unwrap())
            .eq(authored.keys().map(String::as_str)),
        "exact assembly fixture order"
    );
    for (case, fixture) in cases.iter().zip(authored.values()) {
        ag7::assert_assembly_case(case, &fixture["authored_expected"]);
        assert!(case.get("captures").is_none());
    }
}

fn authored_assembly() -> Value {
    serde_json::from_str(include_str!(
        "../fixtures/assembly/base-url/page.expected.json"
    ))
    .unwrap()
}

#[test]
fn aj10_authored_geometry_uses_exact_typed_numbers() {
    let mut authored = authored_assembly();
    let mut decimal = authored.clone();
    for (field, value) in [
        ("requested_viewport", json!([640.0, 480.0])),
        ("layout_viewport_width", json!(640.0)),
        ("layout_artifact_source_width", json!(640.0)),
        ("output_pixels_per_point", json!(1.0)),
        (
            "boxes",
            json!([{"left":0.0,"top":0.0,"right":40.0,"bottom":12.0}]),
        ),
    ] {
        decimal["semantic"]["render"][field] = value;
    }
    for field in ["paint", "output"] {
        decimal["semantic"]["render"][field][0]["rect"] = json!([0.0, 0.0, 40.0, 12.0]);
    }
    assert_ne!(authored, decimal);
    assert_eq!(authored_numbers("assembly", &authored), decimal);

    let right = "/semantic/render/boxes/0/right";
    let fraction = 40.25_f64;
    *authored.pointer_mut(right).unwrap() = json!(fraction);
    *decimal.pointer_mut(right).unwrap() = json!(fraction);
    assert_eq!(authored_numbers("assembly", &authored), decimal);
    for different in [41.0, fraction.next_up()] {
        *authored.pointer_mut(right).unwrap() = json!(different);
        let decoded = authored_numbers("assembly", &authored);
        assert_eq!(decoded.pointer(right), Some(&json!(different)));
        assert_ne!(decoded, decimal);
    }
}

#[test]
fn aj10_authored_geometry_rejects_malformed_coordinates() {
    let authored = authored_assembly();
    for (pointer, invalid) in [
        ("/semantic/render/layout_viewport_width", json!("640")),
        ("/semantic/render/requested_viewport/0", Value::Null),
        ("/semantic/render/boxes/0/right", json!(true)),
        ("/semantic/render/paint/0/rect", json!([0, 0, 40])),
        ("/semantic/render/output/0/rect", json!([0, 0, 40, 12, 0])),
    ] {
        let mut malformed = authored.clone();
        *malformed.pointer_mut(pointer).unwrap() = invalid;
        assert!(
            std::panic::catch_unwind(|| authored_numbers("assembly", &malformed)).is_err(),
            "{pointer}"
        );
    }
    let mut missing = authored;
    missing["semantic"]["render"]["boxes"][0]
        .as_object_mut()
        .unwrap()
        .remove("right");
    assert!(std::panic::catch_unwind(|| authored_numbers("assembly", &missing)).is_err());
}

#[test]
fn aj10_assembly_acceptance_preserves_non_geometry() {
    let authored = authored_assembly();
    let expected = authored_numbers("assembly", &authored);
    let case = json!({
        "test_id":"assembly/base-url", "family":"assembly/static-page",
        "status":"incomplete", "borrowser_status":"PASS", "fields":[],
        "coverage":{"chromium":{"state":"unsupported"}},
        "borrowser_expectation":{"status":"PASS", "expected":expected},
        "local_observations":{"semantic":expected["semantic"],
            "scenarios":[{"schedule":expected["schedules"][0]}]},
    });
    ag7::assert_assembly_case(&case, &expected);

    for (pointer, different) in [
        ("/semantic/discovery/sheets/0/owner", json!(5)),
        ("/semantic/lifecycle/parser_diagnostics/count", json!(0.0)),
        ("/semantic/document_response/status", json!(201)),
        ("/semantic/render/paint/0/rgba/0", json!(52)),
        ("/semantic/style/0/value/value/0", json!(24.0)),
        (
            "/semantic/style/2/value",
            json!({"kind":"css_px","value":20}),
        ),
        ("/semantic/address/active/path", json!("/changed/")),
        (
            "/schedules/0/http_routes",
            json!(["/docs/page.html", "/assets/theme.css"]),
        ),
    ] {
        let mut changed = authored.clone();
        *changed.pointer_mut(pointer).unwrap() = different.clone();
        let changed = authored_numbers("assembly", &changed);
        assert_eq!(changed.pointer(pointer), Some(&different), "{pointer}");
        assert!(
            std::panic::catch_unwind(|| ag7::assert_assembly_case(&case, &changed)).is_err(),
            "{pointer}"
        );
    }
    let mut extra = authored;
    extra["semantic"]["render"]["boxes"][0]["extra"] = json!(1);
    let extra = authored_numbers("assembly", &extra);
    assert!(std::panic::catch_unwind(|| ag7::assert_assembly_case(&case, &extra)).is_err());

    let mut changed_observation = case;
    changed_observation["local_observations"]["semantic"]["render"]["layout_viewport_width"] =
        json!(640);
    assert!(
        std::panic::catch_unwind(|| ag7::assert_assembly_case(&changed_observation, &expected))
            .is_err()
    );
}

#[test]
fn aj10_comparison_invalid_selection_publishes_nothing() {
    let result = command()
        .args(["--suite", "assembly", "canvas/root"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert!(
        String::from_utf8(result.stderr)
            .unwrap()
            .contains("case_results=not_published")
    );
}

#[test]
fn ak10_images_comparison_reports_unsupported_chromium() {
    let authored = ag7::declarations(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/images"),
    );
    let result = command()
        .args(["--suite", "images"])
        .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["schema"], "borrowser.cross-engine-phases.v4");
    assert_eq!(
        report["summary"]["groups"]["images/static-media"]["passed"],
        8
    );
    assert_eq!(report["summary"]["executed_documents"], 0);
    assert_eq!(report["summary"]["incomplete_cases"], 8);
    ag7::assert_structural_fetch_diagnostics(&result.stderr);
    let cases = report["cases"].as_array().unwrap();
    assert_eq!(authored.len(), 8);
    assert!(
        cases
            .iter()
            .map(|case| case["test_id"].as_str().unwrap())
            .eq(authored.keys().map(String::as_str)),
        "exact image fixture order"
    );
    for (case, fixture) in cases.iter().zip(authored.values()) {
        ag7::assert_images_case(case, &fixture["authored_expected"]);
        assert!(case.get("captures").is_none());
    }
}

#[test]
fn ar11_interaction_comparison_matches_authored_snapshots_without_chromium() {
    let mut authored =
        ag7::declarations(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures"));
    authored.retain(|_, fixture| !fixture["interaction"].is_null());
    let result = command()
        .args(["--suite", "interaction"])
        .env_remove("BORROWSER_CHROMIUM_EXECUTABLE")
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["summary"]["executed_documents"], 0);
    let cases = report["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    assert!(
        cases
            .iter()
            .map(|case| case["test_id"].as_str().unwrap())
            .eq(authored.keys().map(String::as_str)),
        "exact interaction fixture order"
    );
    for (case, fixture) in cases.iter().zip(authored.values()) {
        ag7::assert_interaction_case(case, &fixture["authored_expected"]);
    }
}
