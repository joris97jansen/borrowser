//! One embedded catalogue, validated before selection or artifact publication.
use crate::model::{Fixture, FixtureKind, HarnessError};
use crate::projection::{self, Request};

mod generated {
    // The metadata corpus determines which variants the generated source uses.
    #[allow(unused_imports)]
    use crate::model::{
        CanvasColor, Checks, DocumentInput, Expectation, Expected, Fixture, FixtureKind,
        HarnessError, IndependentExpectation, RelationshipKind, TestId, UpstreamAssertion,
        UpstreamSource,
    };
    #[allow(unused_imports)]
    use crate::projection::{ObservationRequest, Request, StyleField, StyleProperty};
    include!(concat!(env!("OUT_DIR"), "/fixtures_generated.rs"));

    pub(super) fn fixtures() -> &'static [Fixture] {
        GENERATED_FIXTURES
    }
}

fn validate_catalogue(fixtures: &[Fixture]) -> Result<(), HarnessError> {
    if fixtures.is_empty() {
        return Err(HarnessError::new(
            "fixture.configuration",
            "empty embedded fixture catalogue",
        ));
    }
    for (index, fixture) in fixtures.iter().enumerate() {
        let validate = || {
            if index > 0 && fixtures[index - 1].id.0 >= fixture.id.0 {
                return Err(HarnessError::new(
                    "fixture.configuration",
                    "fixture identities must be unique and sorted",
                ));
            }
            if fixture.id.0.starts_with("images/")
                || matches!(fixture.input, crate::model::FixtureInput::Images(_))
            {
                return crate::images::validate_fixture(fixture);
            }
            if let crate::model::FixtureInput::Networking(input) = fixture.input {
                let case = input.case()?;
                if let FixtureKind::Runnable { checks } = fixture.kind {
                    if fixture.requires_javascript {
                        return Err(crate::networking::observations::error(
                            "runnable networking requires no JS",
                        ));
                    }
                    let crate::model::Checks::Independent(independent) = checks else {
                        return Err(crate::networking::observations::error(
                            "networking requires independent checks",
                        ));
                    };
                    let crate::model::Expected::Networking(json) = independent.expected else {
                        return Err(crate::networking::observations::error(
                            "networking expectation required",
                        ));
                    };
                    crate::networking::expected(json, &case)?;
                } else if matches!(
                    case,
                    crate::networking::input::NetworkingCase::Deferred { .. }
                ) && !matches!(fixture.kind, FixtureKind::Unsupported { .. })
                {
                    return Err(crate::networking::observations::error(
                        "deferred networking requires unsupported classification",
                    ));
                }
                return Ok(());
            }
            if let crate::model::FixtureInput::Addressing(input) = fixture.input {
                let case = input.case()?;
                if fixture.requires_javascript
                    && matches!(fixture.kind, FixtureKind::Runnable { .. })
                {
                    return Err(HarnessError::new(
                        "fixture.configuration",
                        "runnable addressing fixture requires JavaScript",
                    ));
                }
                if let FixtureKind::Runnable { checks } = fixture.kind {
                    let crate::model::Checks::Independent(independent) = checks else {
                        return Err(HarnessError::new(
                            "fixture.configuration",
                            "addressing does not support reference relationships",
                        ));
                    };
                    let crate::model::Expected::Addressing(json) = independent.expected else {
                        return Err(HarnessError::new(
                            "fixture.configuration",
                            "addressing requires addressing expectations",
                        ));
                    };
                    crate::addressing::expected(json, &case)?;
                }
                return Ok(());
            }
            if matches!(fixture.input, crate::model::FixtureInput::Assembly(_)) {
                return crate::assembly::validate_fixture(fixture);
            }
            if let crate::model::FixtureInput::Interaction(input) = fixture.input {
                let Some(crate::model::IndependentExpectation {
                    expected: crate::model::Expected::Interaction(expected),
                    disposition: crate::model::Expectation::Match,
                }) = fixture.independent()
                else {
                    return Err(HarnessError::new(
                        "fixture.configuration",
                        "interaction snapshot required",
                    ));
                };
                return input.validate(expected);
            }
            projection::validate_request(fixture.request())?;
            if matches!(fixture.kind, FixtureKind::Runnable { .. })
                && matches!(fixture.request().dom, Request::NotRequested)
                && fixture.request().styles.is_empty()
                && matches!(fixture.request().layout, Request::NotRequested)
                && matches!(fixture.request().canvas, Request::NotRequested)
            {
                return Err(HarnessError::new(
                    "fixture.configuration",
                    "no observation requested",
                ));
            }
            if let FixtureKind::Runnable { .. } = fixture.kind {
                if fixture.requires_javascript {
                    return Err(HarnessError::new(
                        "fixture.configuration",
                        "runnable fixture requires JavaScript",
                    ));
                }
                if let Some(independent) = fixture.independent() {
                    independent
                        .expected
                        .observations()?
                        .validate(fixture.request())?;
                }
                let mut documents = vec![fixture.phase()?.0];
                if let Some((_, reference)) = fixture.reference() {
                    crate::relationship::validate_scope(fixture.request())?;
                    documents.push(reference);
                }
                for doc in documents {
                    use sha2::{Digest, Sha256};
                    if doc.sha256 != format!("{:x}", Sha256::digest(doc.html)) {
                        return Err(HarnessError::new(
                            "fixture.source",
                            "embedded byte hash mismatch",
                        ));
                    }
                    crate::metadata_links::validate(&doc.links()?)
                        .map_err(|e| HarnessError::new("fixture.links", e))?;
                }
            }
            Ok(())
        };
        validate().map_err(|error: HarnessError| {
            HarnessError::new(
                error.code,
                format!(
                    "{} ({}): {}",
                    fixture.metadata_source, fixture.id.0, error.detail
                ),
            )
        })?;
    }
    if fixtures.iter().any(|f| f.id.0.starts_with("images/"))
        && !fixtures
            .iter()
            .filter(|f| f.id.0.starts_with("images/"))
            .map(|f| f.id.0)
            .eq(crate::images::input::IDS.iter().copied())
    {
        return Err(HarnessError::new(
            "fixture.configuration",
            "incomplete images suite",
        ));
    }
    Ok(())
}

pub(crate) fn catalogue() -> Result<&'static [Fixture], HarnessError> {
    let fixtures = generated::fixtures();
    validate_catalogue(fixtures)?;
    Ok(fixtures)
}

pub(crate) fn select(id: Option<&str>) -> Result<Vec<&'static Fixture>, HarnessError> {
    select_suite(None, id)
}

/// Harness selection only; execution backends receive selected documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Suite {
    Ci,
    Extended,
    Addressing,
    Networking,
    Assembly,
    Images,
    Interaction,
}

const CI: &[&str] = &[
    "canvas/cascade",
    "canvas/root",
    "dom/structure",
    "dom/template-namespaces",
    "layout/block-boxes",
    "style/cascade-inheritance",
    "wpt-style/background-color-mismatch",
];
const EXTENDED: &[&str] = &[
    "canvas/cascade",
    "canvas/root",
    "dom/structure",
    "dom/template-namespaces",
    "layout/block-boxes",
    "style/cascade-inheritance",
    "wpt-style/background-color-mismatch",
    "wpt/rgb-alias-p6",
    "wpt/rgb-comments-p6",
    "wpt/unsupported/first-child-js",
    "wpt/unsupported/testdriver",
];

const ADDRESSING: &[&str] = &[
    "addressing/base-frozen",
    "addressing/base-rejected",
    "addressing/base-selection",
    "addressing/css-contexts",
    "addressing/css-external",
    "addressing/css-inline",
    "addressing/css-invalid-base",
    "addressing/css-missing-base",
    "addressing/document-default",
    "addressing/document-file-origin",
    "addressing/html-boundaries",
    "addressing/html-resources",
    "addressing/opaque-base",
    "addressing/origins-blob-fallback",
    "addressing/origins-opaque",
    "addressing/origins-tuples",
    "addressing/relative-resolution",
    "addressing/resource-keys",
    "addressing/scheme-capabilities",
    "addressing/unsupported-about-inheritance",
    "addressing/unsupported-blob-entry",
    "addressing/url-diagnostics",
    "addressing/url-failures",
    "addressing/url-normalization",
];

const NETWORKING: &[&str] = &[
    "networking/fetch/body-bytes",
    "networking/fetch/body-limit",
    "networking/fetch/empty-body",
    "networking/fetch/empty-location",
    "networking/fetch/headers",
    "networking/fetch/invalid-location",
    "networking/fetch/missing-location",
    "networking/fetch/network-error",
    "networking/fetch/redirect-loops",
    "networking/fetch/redirect-target-failure",
    "networking/fetch/redirects",
    "networking/fetch/repeated-location",
    "networking/fetch/response-200",
    "networking/fetch/response-404",
    "networking/fetch/response-500",
    "networking/fetch/unsupported-javascript-fetch",
    "networking/fetch/unsupported-only-if-cached",
    "networking/fetch/unsupported-scheme",
];

impl Suite {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ci => "ci",
            Self::Extended => "extended",
            Self::Addressing => "addressing",
            Self::Networking => "networking",
            Self::Assembly => "assembly",
            Self::Images => "images",
            Self::Interaction => "interaction",
        }
    }

    fn members(self) -> &'static [&'static str] {
        match self {
            Self::Ci => CI,
            Self::Extended => EXTENDED,
            Self::Addressing => ADDRESSING,
            Self::Networking => NETWORKING,
            Self::Assembly => crate::assembly::input::IDS,
            Self::Images => crate::images::input::IDS,
            Self::Interaction => crate::interaction::IDS,
        }
    }
}

pub(crate) fn select_suite(
    suite: Option<Suite>,
    id: Option<&str>,
) -> Result<Vec<&'static Fixture>, HarnessError> {
    select_from(generated::fixtures(), suite, id)
}

pub(crate) fn select_from<'a>(
    fixtures: &'a [Fixture],
    suite: Option<Suite>,
    id: Option<&str>,
) -> Result<Vec<&'a Fixture>, HarnessError> {
    // Validate the entire catalogue even when selecting one member. Validate
    // named membership only on that path: legacy standalone catalogues remain valid.
    validate_catalogue(fixtures)?;
    if let Some(suite) = suite {
        let members = suite.members();
        if suite == Suite::Networking {
            for fixture in fixtures.iter().filter(|f| {
                members.contains(&f.id.0)
                    && f.id.0 != "networking/fetch/unsupported-only-if-cached"
                    && f.id.0 != "networking/fetch/unsupported-javascript-fetch"
            }) {
                if !matches!(fixture.input, crate::model::FixtureInput::Networking(_))
                    || !matches!(fixture.kind, FixtureKind::Runnable { .. })
                    || !matches!(
                        fixture.independent().map(|v| v.disposition),
                        Some(crate::model::Expectation::Match)
                    )
                {
                    return Err(crate::networking::observations::error(
                        "required networking coverage must remain runnable with match expectations",
                    ));
                }
            }
        }
        if members.windows(2).any(|pair| pair[0] >= pair[1])
            || members.iter().any(|id| {
                !fixtures.iter().any(|f| {
                    f.id.0 == *id
                        && (suite != Suite::Assembly
                            || matches!(f.input, crate::model::FixtureInput::Assembly(_)))
                        && (suite != Suite::Interaction
                            || matches!(f.input, crate::model::FixtureInput::Interaction(_)))
                })
            })
        {
            return Err(HarnessError::new(
                "fixture.configuration",
                format!(
                    "{} suite members must exist, be unique and sorted",
                    suite.name()
                ),
            ));
        }
    }
    let selected: Vec<_> = fixtures
        .iter()
        .filter(|f| suite.is_none_or(|suite| suite.members().contains(&f.id.0)))
        .filter(|f| id.is_none_or(|id| f.id.0 == id))
        .collect();
    if selected.is_empty() {
        return Err(HarnessError::new(
            "fixture.selection",
            match id {
                Some(id) => match suite {
                    Some(suite) => format!("test identity {id:?} is not in suite {}", suite.name()),
                    None => format!("unknown test identity {id:?}"),
                },
                None => "empty fixture selection".into(),
            },
        ));
    }
    Ok(selected)
}

#[cfg(test)]
pub(crate) fn fixture(id: &str) -> &'static Fixture {
    catalogue()
        .expect("test catalogue")
        .iter()
        .find(|f| f.id.0 == id)
        .expect("named baseline fixture")
}

// Independent original-fixture acceptance set, never a discovery registry.
#[cfg(test)]
pub(crate) fn baseline() -> &'static [Fixture] {
    static BASELINE: std::sync::OnceLock<[Fixture; 6]> = std::sync::OnceLock::new();
    BASELINE.get_or_init(|| {
        [
            "canvas/root",
            "canvas/cascade",
            "dom/structure",
            "dom/template-namespaces",
            "style/cascade-inheritance",
            "layout/block-boxes",
        ]
        .map(|id| *fixture(id))
    })
}

#[cfg(test)]
mod tests;
