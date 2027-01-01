use std::process::Command;
#[test]
fn local_build_identity_is_optional_and_aws_arguments_fail_before_credentials() {
    let exe = env!("CARGO_BIN_EXE_borrowser-conformance");
    let info = Command::new(exe)
        .arg("--ag4-artifact-info")
        .output()
        .unwrap();
    assert!(info.status.success());
    let v: serde_json::Value = serde_json::from_slice(&info.stdout).unwrap();
    fn declarations(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                declarations(&entry.path(), out);
            } else if entry
                .file_name()
                .to_str()
                .unwrap()
                .ends_with(".fixture.json")
            {
                out.push(entry.path());
            }
        }
    }
    fn selection(value: &serde_json::Value, compared: serde_json::Value) -> serde_json::Value {
        use serde_json::json;
        if value.is_null() {
            return json!({"kind":"not_requested"});
        }
        match value["kind"].as_str().unwrap() {
            "compare" => json!({"kind":"compare","value":compared}),
            "unsupported" => json!({"kind":"unsupported","value":value["reason"]}),
            _ => panic!("fixture request"),
        }
    }
    let mut paths = vec![];
    declarations(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures"),
        &mut paths,
    );
    let mut expected = vec![];
    for path in paths {
        use serde_json::{Value, json};
        use sha2::Digest;
        let m: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if m["classification"]["kind"] != "runnable" {
            continue;
        }
        let o = &m["observations"];
        let styles=o["styles"].as_array().map(|s|s.iter().map(|f|json!({"target":f["target"],"property":f["property"],"selection":selection(&f["selection"],Value::Null)})).collect::<Vec<_>>()).unwrap_or_default();
        let request = json!({"dom":selection(&o["dom"],Value::Null),"styles":styles,"layout":selection(&o["layout"],o["layout"]["targets"].clone()),"canvas":selection(&o["canvas"],Value::Null)});
        for (role, input) in [
            ("test", &m["input"]),
            ("reference", &m["relationship"]["input"]),
        ] {
            if input.is_null() {
                continue;
            }
            let bytes =
                std::fs::read(path.parent().unwrap().join(input.as_str().unwrap())).unwrap();
            expected.push(json!({"case_id":m["id"],"role":role,"source_sha256":format!("{:x}",sha2::Sha256::digest(bytes)),"request":request}));
        }
    }
    expected.sort_by_key(|d| {
        (
            d["case_id"].as_str().unwrap().to_owned(),
            d["role"] == "reference",
        )
    });
    assert!(!expected.is_empty());
    assert_eq!(v["fixtures"], serde_json::json!(expected));
    for args in [
        vec!["--compare-aws"],
        vec!["--aws-cleanup"],
        vec!["--compare-aws", "unknown"],
    ] {
        let o = Command::new(exe)
            .args(args)
            .env("AWS_ACCESS_KEY_ID", "invalid-test-value")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2));
        assert!(o.stdout.is_empty());
        assert!(!o.stderr.is_empty());
    }
}

#[test]
fn ag8_aws_execution_failures_and_harness_selection_have_distinct_provenance() {
    for (args, origin) in [
        (vec!["--compare-aws"], "aws"),
        (vec!["--compare-aws", "unknown"], "harness"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
            .args(args)
            .env("AWS_CONFIG_FILE", "/must/not/be/accessed")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains(&format!(
            "RUN_ERROR scope=invocation errors=1 origin={origin}"
        )));
        assert!(stderr.contains("case_results=not_published"));
        assert!(!stderr.contains("UNSUPPORTED"));
        assert!(!stderr.contains("SKIP"));
    }
}

#[test]
fn ai9_networking_only_aws_comparison_executes_locally_without_cloud_configuration() {
    let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .args(["--compare-aws", "networking/fetch/response-200"])
        .env("AWS_CONFIG_FILE", "/must/not/read")
        .env("AWS_SHARED_CREDENTIALS_FILE", "/must/not/read")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["cases"][0]["borrowser_status"], "PASS");
    assert_eq!(report["summary"]["executed_documents"], 0);
    assert_eq!(report["summary"]["equal_fields"], 0);
    assert_eq!(report["environment"]["phases"]["state"], "inapplicable");
}

#[test]
fn aj10_exact_aws_comparison_is_local_only() {
    let exe = env!("CARGO_BIN_EXE_borrowser-conformance");
    let result = Command::new(exe)
        .args(["--compare-aws", "assembly/simple-document"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    assert!(result.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["summary"]["executed_documents"], 0);
    assert_eq!(json["cases"][0]["borrowser_expectation"]["status"], "PASS");
    assert_eq!(
        json["cases"][0]["coverage"]["chromium"]["state"],
        "unsupported"
    );
}

#[test]
fn ak10_exact_aws_comparison_is_local_only() {
    let exe = env!("CARGO_BIN_EXE_borrowser-conformance");
    let result = Command::new(exe)
        .args(["--compare-aws", "images/simple-png"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(3));
    assert!(result.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["summary"]["executed_documents"], 0);
    assert_eq!(json["cases"][0]["borrowser_expectation"]["status"], "PASS");
    assert_eq!(
        json["cases"][0]["coverage"]["chromium"]["state"],
        "unsupported"
    );
}

#[test]
fn ar11_exact_aws_comparison_is_local_only() {
    let output = Command::new(env!("CARGO_BIN_EXE_borrowser-conformance"))
        .args(["--compare-aws", "interaction/submission"])
        .env("AWS_CONFIG_FILE", "/must/not/read")
        .env("AWS_SHARED_CREDENTIALS_FILE", "/must/not/read")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["executed_documents"], 0);
    assert_eq!(
        report["cases"][0]["borrowser_expectation"]["status"],
        "PASS"
    );
    assert_eq!(
        report["cases"][0]["coverage"]["chromium"]["state"],
        "unsupported"
    );
}
