//! One-time grammar-migration audit against the immutable approved-base expectations.
//! Production hashing always consumes full v2 snapshots; the private RAII mode
//! reconstructs only the known old grammar for these six fixed regression inputs.
//! The approved component-boundary repair has one reviewed semantic delta; OLD
//! remains the immutable approved-base record.
use crate::computed::fuzz::{CssValueFuzzConfig, run_seeded_value_fuzz_case};
use crate::fuzz_regressions::{
    CssFuzzRegressionProfile, CssFuzzRegressionTool,
    render_css_fuzz_regression_summary_with_profile, render_values_summary,
};
const OLD: [(&str, &str); 6] = [
    (
        "rg-css-cascade-selector-limit-trigger-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_cascade
profile: selector-limit-zero
seed: 0
termination: selector-matching-limit-exceeded
input-bytes: 31
decoded-bytes: 31
stylesheet-cases-observed: 2
resolved-elements-observed: 0
computed-elements-observed: 0
digest: 16659878273259462035
"###,
    ),
    (
        "rg-css-parser-malformed-recovery-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_parser
profile: default
seed: 0
termination: completed
input-bytes: 56
decoded-bytes: 56
rules-observed: 1
declarations-observed: 1
component-values-observed: 4
diagnostics-observed: 2
hit-limit: false
digest: 4399099515594142102
"###,
    ),
    (
        "rg-css-selector-matching-sibling-axis-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_selector_matching
profile: default
seed: 0
termination: completed
input-bytes: 21
decoded-bytes: 21
selector-cases-observed: 2
elements-observed: 36
parsed-cases: 2
unsupported-cases: 0
invalid-cases: 0
matched-targets-observed: 1
unmatched-targets-observed: 71
unsupported-targets-observed: 0
invalid-targets-observed: 0
limit-errors-observed: 0
digest: 5249538639164088338
"###,
    ),
    (
        "rg-css-selector-parser-attribute-combinator-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_selector_parser
profile: default
seed: 0
termination: completed
input-bytes: 62
decoded-bytes: 62
selector-cases-observed: 2
parsed-cases: 2
unsupported-cases: 0
invalid-cases: 0
resource-limit-invalid-cases: 0
digest: 2309176676957599015
"###,
    ),
    (
        "rg-css-tokenizer-malformed-comment-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_tokenizer
profile: default
seed: 0
termination: completed
input-bytes: 24
decoded-bytes: 24
tokens-observed: 2
diagnostics-observed: 1
hit-limit: false
digest: 16698978721194329519
"###,
    ),
    (
        "rg-css-values-malformed-function-2026-04-26",
        r###"version: 1
css-fuzz-regression
tool: css_values
profile: default
seed: 0
termination: completed
input-bytes: 16
decoded-bytes: 16
properties-observed: 35
value-cases-observed: 105
missing-declaration-value-cases: 0
specified-ok-cases: 57
specified-error-cases: 48
computed-ok-cases: 57
computed-error-cases: 0
digest: 17483231146213737592
"###,
    ),
];
const REVIEWED_COMPONENT_BOUNDARY_DELTA: (&str, &str, &str) = (
    "rg-css-values-malformed-function-2026-04-26",
    "digest: 17483231146213737592\n",
    "digest: 10470308515281452222\n",
);

const PRE_AQ5: &str = r###"version: 1
css-fuzz-regression
tool: css_values
profile: default
seed: 0
termination: completed
input-bytes: 16
decoded-bytes: 16
properties-observed: 35
value-cases-observed: 105
missing-declaration-value-cases: 0
specified-ok-cases: 57
specified-error-cases: 48
computed-ok-cases: 57
computed-error-cases: 0
digest: 10794484564431606556
"###;

thread_local! {
    static RECONSTRUCT: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

struct Reconstruct;
impl Reconstruct {
    fn start() -> Self {
        assert!(RECONSTRUCT.replace(Some((0, 0))).is_none());
        Self
    }
    fn verify(&self) {
        assert_eq!(RECONSTRUCT.get(), Some((30, 20)));
    }
}
impl Drop for Reconstruct {
    fn drop(&mut self) {
        RECONSTRUCT.set(None);
    }
}

// Enabled only for the fixed values input below. Nested parser output, computed
// fields and errors remain byte-for-byte evidence in both reconstructions.
pub(super) fn pre_aq5_snapshot(snapshot: &str) -> Option<String> {
    let (mut contracts, mut successes) = RECONSTRUCT.get()?;
    assert!(snapshot.starts_with("version: 1\ncomputed-value\n"));
    let mut old = String::new();
    for line in snapshot.split_inclusive('\n') {
        old.push_str(match line {
            "specified-contract: length\n" => {
                contracts += 1;
                "specified-contract: absolute-length\n"
            }
            "specified-kind: length\n" => {
                successes += 1;
                "specified-kind: absolute-length\n"
            }
            other => other,
        });
    }
    RECONSTRUCT.set(Some((contracts, successes)));
    Some(old)
}

fn render_historical_values(bytes: &[u8]) -> String {
    // The audited seed is 0 and the original 35 properties are still the
    // canonical prefix. The promoted fixture separately replays the full registry.
    let config = CssValueFuzzConfig {
        seed: 0,
        max_property_cases: 35,
        ..CssValueFuzzConfig::default()
    };
    let summary = run_seeded_value_fuzz_case(bytes, config).unwrap();
    render_values_summary(
        CssFuzzRegressionTool::Values,
        CssFuzzRegressionProfile::Default,
        &summary,
    )
}

// AP2 adds a distinct line-width contract and changes the generated width
// and style inputs for the physical borders in the original property prefix.
fn ap2_border_values(summary: &str) -> String {
    summary
        .replace("specified-ok-cases: 57", "specified-ok-cases: 53")
        .replace("specified-error-cases: 48", "specified-error-cases: 52")
        .replace("computed-ok-cases: 57", "computed-ok-cases: 53")
}

#[test]
fn aq5_labels_preserve_promoted_values_behavior() {
    let bytes = include_bytes!(
        "../../../tests/regressions/css_fuzz/rg-css-values-malformed-function-2026-04-26/input.bin"
    );
    let render = || render_historical_values(bytes);
    let audit = Reconstruct::start();
    // AM9 changes the generated line keyword cases, while the length
    // reconstruction and historical counters remain the same.
    let current_inputs = ap2_border_values(PRE_AQ5);
    assert_eq!(
        render(),
        current_inputs.replace("10794484564431606556", "14232574105797363253")
    );
    audit.verify();
    drop(audit);
    let current = render();
    assert_eq!(
        current.split_once("digest: ").unwrap().0,
        current_inputs.split_once("digest: ").unwrap().0
    );
    assert_ne!(current, PRE_AQ5);
}

#[test]
fn aj8_snapshot_grammar_migration_preserves_reviewed_promoted_fuzz_behaviors() {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            super::AJ8_LEGACY_GRAMMAR_AUDIT.with(|flag| flag.set(false));
        }
    }
    assert!(!super::AJ8_LEGACY_GRAMMAR_AUDIT.with(|flag| flag.replace(true)));
    let restore = Restore;
    for (directory, expected) in OLD {
        let field = |name: &str| {
            expected
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .unwrap()
        };
        let tool = CssFuzzRegressionTool::parse(field("tool: ")).unwrap();
        let profile = CssFuzzRegressionProfile::parse(field("profile: ")).unwrap();
        let seed = field("seed: ").parse().unwrap();
        let input = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/regressions/css_fuzz")
            .join(directory)
            .join("input.bin");
        let bytes = std::fs::read(input).unwrap();
        let audit = (directory == REVIEWED_COMPONENT_BOUNDARY_DELTA.0).then(Reconstruct::start);
        let actual = if audit.is_some() {
            assert_eq!(seed, 0);
            assert_eq!(tool, CssFuzzRegressionTool::Values);
            assert_eq!(profile, CssFuzzRegressionProfile::Default);
            render_historical_values(&bytes)
        } else {
            render_css_fuzz_regression_summary_with_profile(tool, profile, &bytes, seed).unwrap()
        };
        if let Some(audit) = audit {
            audit.verify();
        }
        let expected_current = if directory == REVIEWED_COMPONENT_BOUNDARY_DELTA.0 {
            let (_, old_digest, corrected_digest) = REVIEWED_COMPONENT_BOUNDARY_DELTA;
            assert_eq!(
                expected.matches(old_digest).count(),
                1,
                "immutable AJ8 baseline changed"
            );
            ap2_border_values(expected)
                .replacen(old_digest, corrected_digest, 1)
                // AM9 line keyword coverage and AP2 physical borders change
                // this audited value stream.
                .replace("10470308515281452222", "9686390448064905666")
                .replace("9686390448064905666", "11649804096092813991")
        } else {
            expected.to_string()
        };
        assert_eq!(
            actual, expected_current,
            "reviewed behavior drift in {directory}"
        );
    }
    drop(restore);
    println!("AJ8 legacy grammar audit rows=6");
}
