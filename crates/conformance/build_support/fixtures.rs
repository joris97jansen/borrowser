#[allow(dead_code)]
#[path = "../src/assembly/input.rs"]
mod assembly_input;
#[allow(dead_code)]
#[path = "../src/images/input.rs"]
mod images_input;
use assembly_input as http;
use images_input::{ImageRoute, Images};
// AG6 build input only. Execution consumes the generated existing Fixture model.
#[path = "../src/addressing/input.rs"]
mod addressing_input;
use addressing_input as purpose;
#[allow(dead_code)]
#[path = "../src/networking/bounds.rs"]
mod bounds;
mod external;
#[allow(dead_code)]
#[path = "../src/networking/input.rs"]
mod networking_input;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureMetadata {
    id: String,
    input: Option<String>,
    requires_javascript: bool,
    classification: ClassificationMetadata,
    observations: Option<ObservationMetadata>,
    addressing: Option<addressing_input::AddressingCase>,
    networking: Option<networking_input::NetworkingCase>,
    assembly: Option<AssemblyMetadata>,
    images: Option<Images>,
    interaction: Option<InteractionMetadata>,
    expectation: Option<ExpectationMetadata>,
    expected: Option<ExpectedMetadata>,
    provenance: Option<external::Provenance>,
    upstream_assertion: Option<external::UpstreamAssertion>,
    relationship: Option<external::Relationship>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InteractionMetadata {
    commands: Vec<serde_json::Value>,
    response: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ClassificationMetadata {
    Runnable {},
    Unsupported { reason: String },
    Skipped { reason: String },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ExpectationMetadata {
    Match {},
    KnownFailure { reason: String },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ExpectedMetadata {
    Canvas { rgb8: [u8; 3] },
    Projection { path: String },
    Addressing { path: String },
    Networking { path: String },
    Assembly { path: String },
    Images { path: String },
    Interaction { path: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservationMetadata {
    dom: Option<FamilyMetadata>,
    #[serde(default)]
    styles: Vec<StyleMetadata>,
    layout: Option<LayoutMetadata>,
    canvas: Option<FamilyMetadata>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum FamilyMetadata {
    Compare {},
    Unsupported { reason: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StyleMetadata {
    target: String,
    property: String,
    selection: FamilyMetadata,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum LayoutMetadata {
    Compare { targets: Vec<String> },
    Unsupported { reason: String },
}

// Rust's string Debug formatter emits a quoted, escaped Rust string literal.
// Never interpolate metadata as identifiers, expressions, or raw string bodies.
fn literal(value: &str) -> String {
    format!("{value:?}")
}

fn reason(value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err("reason must not be blank".into())
    } else {
        Ok(())
    }
}

fn relative(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.contains(['\\', ':'])
        || value.chars().any(char::is_control)
        || value.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        Err(format!("invalid relative path {value:?}"))
    } else {
        Ok(())
    }
}

fn walk(root: &Path, relative_dir: &str, files: &mut BTreeSet<String>) -> Result<(), String> {
    let directory = root.join(relative_dir);
    let metadata =
        fs::symlink_metadata(&directory).map_err(|e| format!("fixtures/{relative_dir}: {e}"))?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!(
            "fixtures/{relative_dir}: expected a regular directory"
        ));
    }
    let mut entries = fs::read_dir(&directory)
        .map_err(|e| format!("fixtures/{relative_dir}: {e}"))?
        .map(|entry| {
            let entry = entry.map_err(|e| format!("fixtures/{relative_dir}: {e}"))?;
            entry
                .file_name()
                .into_string()
                .map_err(|_| format!("fixtures/{relative_dir}: non-UTF-8 entry name"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort();
    for name in entries {
        let path = if relative_dir.is_empty() {
            name
        } else {
            format!("{relative_dir}/{name}")
        };
        relative(&path).map_err(|e| format!("fixtures/{path}: {e}"))?;
        let metadata =
            fs::symlink_metadata(root.join(&path)).map_err(|e| format!("fixtures/{path}: {e}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("fixtures/{path}: symlinks are not allowed"));
        }
        if metadata.is_dir() {
            walk(root, &path, files)?;
        } else if metadata.is_file() {
            files.insert(path);
        } else {
            return Err(format!("fixtures/{path}: expected a regular file"));
        }
    }
    Ok(())
}

fn reference(declaration: &str, value: &str, files: &BTreeSet<String>) -> Result<String, String> {
    relative(value)?;
    let path = match declaration.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/{value}"),
        None => value.into(),
    };
    if !files.contains(&path) {
        return Err(format!("missing regular file fixtures/{path}"));
    }
    Ok(path)
}

fn embedded(path: &str, text: bool) -> String {
    format!(
        "{}!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {}))",
        if text { "include_str" } else { "include_bytes" },
        literal(&format!("/fixtures/{path}"))
    )
}

fn family(selection: Option<&FamilyMetadata>) -> Result<String, String> {
    Ok(match selection {
        None => "Request::NotRequested".into(),
        Some(FamilyMetadata::Compare {}) => "Request::Compare(())".into(),
        Some(FamilyMetadata::Unsupported { reason: text }) => {
            reason(text)?;
            format!("Request::Unsupported {{ reason: {} }}", literal(text))
        }
    })
}

fn observations(value: &ObservationMetadata, runnable: bool) -> Result<String, String> {
    if runnable
        && value.dom.is_none()
        && value.styles.is_empty()
        && value.layout.is_none()
        && value.canvas.is_none()
    {
        return Err("observations: at least one observation must be requested".into());
    }
    let mut styles = Vec::new();
    for field in &value.styles {
        if field.target.is_empty() || field.property.trim().is_empty() {
            return Err("observations.styles: target and property must not be empty".into());
        }
        let property = match &field.selection {
            FamilyMetadata::Compare {} => {
                let variant = match field.property.as_str() {
                    "color" => "Color",
                    "background-color" => "BackgroundColor",
                    "font-size" => "FontSize",
                    "display" => "Display",
                    _ => {
                        return Err(format!(
                            "observations.styles: unsupported compared property {:?}",
                            field.property
                        ));
                    }
                };
                format!("Request::Compare(StyleProperty::{variant})")
            }
            FamilyMetadata::Unsupported { reason: text } => {
                reason(text)?;
                format!("Request::Unsupported {{ reason: {} }}", literal(text))
            }
        };
        styles.push(format!(
            "StyleField {{ target: {}, name: {}, property: {property} }}",
            literal(&field.target),
            literal(&field.property)
        ));
    }
    let layout = match &value.layout {
        None => "Request::NotRequested".into(),
        Some(LayoutMetadata::Compare { targets }) => format!(
            "Request::Compare(&[{}])",
            targets
                .iter()
                .map(|s| literal(s))
                .collect::<Vec<_>>()
                .join(",")
        ),
        Some(LayoutMetadata::Unsupported { reason: text }) => {
            reason(text)?;
            format!("Request::Unsupported {{ reason: {} }}", literal(text))
        }
    };
    Ok(format!(
        "ObservationRequest {{ dom: {}, styles: &[{}], layout: {layout}, canvas: {} }}",
        family(value.dom.as_ref())?,
        styles.join(","),
        family(value.canvas.as_ref())?
    ))
}

fn provenance(p: &external::Provenance) -> String {
    format!(
        "UpstreamSource {{ repository: {}, revision: {}, path: {}, sha256: {}, license: {}, license_sha256: {}, attribution: {} }}",
        literal(&p.repository),
        literal(&p.revision),
        literal(&p.path),
        literal(&p.sha256),
        literal(&p.license.path),
        literal(&p.license.sha256),
        literal(&p.attribution)
    )
}

#[allow(clippy::too_many_arguments)]
fn document_source(
    root: &Path,
    declaration: &str,
    input: &str,
    bytes: &[u8],
    p: Option<&external::Provenance>,
    facts: Option<&external::Facts>,
    files: &BTreeSet<String>,
    references: &mut Vec<String>,
) -> Result<String, String> {
    if let Some(p) = p {
        external::validate_provenance(p, bytes)?;
        if !input.ends_with(&format!("/raw/{}", p.path)) {
            return Err("upstream path must be mirrored beneath raw/".into());
        }
        let license = reference(declaration, &p.license.path, files)?;
        if external::sha256(&fs::read(root.join(&license)).map_err(|e| e.to_string())?)
            != p.license.sha256
        {
            return Err("licence hash mismatch".into());
        }
        references.push(license);
    }
    let links = serde_json::to_string(&facts.map(|f| f.links.as_slice()).unwrap_or(&[]))
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "DocumentInput {{ source: {}, html: {}, sha256: {}, provenance: {}, metadata_links: {} }}",
        literal(&format!("fixtures/{input}")),
        embedded(input, false),
        literal(&external::sha256(bytes)),
        p.map_or("None".into(), |p| format!("Some({})", provenance(p))),
        literal(&links)
    ))
}

/// Discover only the fixed crate fixture root. No runtime files are produced.
/// The returned source is deterministic across checkout/build locations.
pub fn generate(manifest_dir: &Path) -> Result<String, String> {
    let root = manifest_dir.join("fixtures");
    let mut files = BTreeSet::new();
    walk(&root, "", &mut files)?;
    let declarations: Vec<_> = files
        .iter()
        .filter(|s| s.ends_with(".fixture.json"))
        .collect();
    if declarations.is_empty() {
        return Err("fixtures: no *.fixture.json declarations discovered".into());
    }
    let mut fixtures = BTreeMap::new();
    let mut referenced = BTreeSet::new();
    for path in declarations {
        let compile = || -> Result<(String, String, Vec<String>), String> {
            let is_assembly = path.starts_with("assembly/");
            let is_images = path.starts_with("images/");
            let limit = if is_images {
                images_input::DECLARATION
            } else if is_assembly {
                assembly_input::DECLARATION
            } else {
                bounds::DECLARATION
            };
            let bytes = bounds::read(&root.join(path), limit)?;
            let metadata: FixtureMetadata =
                serde_json::from_slice(&bytes).map_err(|e| format!("metadata: {e}"))?;
            if metadata.id.split('/').any(|part| {
                part.is_empty()
                    || !part.as_bytes()[0].is_ascii_alphanumeric()
                    || !part.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'
                    })
            }) {
                return Err(format!("id: invalid fixture identity {:?}", metadata.id));
            }
            if is_assembly != metadata.assembly.is_some() {
                return Err("assembly declarations must use the assembly fixture root".into());
            }
            if is_images != metadata.images.is_some()
                || is_images != metadata.id.starts_with("images/")
            {
                return Err("images root mismatch".into());
            }
            let is_interaction = path.starts_with("interaction/");
            if is_interaction != metadata.interaction.is_some()
                || is_interaction != metadata.id.starts_with("interaction/")
            {
                return Err("interaction root mismatch".into());
            }
            if let Some(case) = &metadata.interaction {
                return compile_interaction(&root, path, &metadata, case, &files);
            }
            if let Some(case) = &metadata.images {
                return compile_images(&root, path, &metadata, case, &files, &bytes);
            }
            if let Some(case) = &metadata.assembly {
                return compile_assembly(&root, path, &metadata, case, &files, &bytes);
            }
            if let Some(case) = &metadata.networking {
                return compile_networking(&root, path, &metadata, case, &files);
            }
            if let Some(case) = &metadata.addressing {
                return compile_addressing(&root, path, &metadata, case, &files);
            }
            let input = reference(
                path,
                metadata
                    .input
                    .as_deref()
                    .ok_or("input: required for phase fixtures")?,
                &files,
            )
            .map_err(|e| format!("input: {e}"))?;
            if !input.ends_with(".html") {
                return Err("input: expected an .html file".into());
            }
            let html = fs::read(root.join(&input)).map_err(|e| format!("input: {e}"))?;
            std::str::from_utf8(&html).map_err(|e| format!("input: expected UTF-8: {e}"))?;
            let mut references = vec![input.clone()];
            let runnable = matches!(metadata.classification, ClassificationMetadata::Runnable {});
            let selections = metadata
                .observations
                .as_ref()
                .ok_or("observations: required for phase fixtures")?;
            let request = observations(selections, runnable)?;
            if metadata.provenance.is_some() != metadata.upstream_assertion.is_some() {
                return Err("provenance and upstream_assertion must be declared together".into());
            }
            let inspected = metadata.provenance.is_some() || metadata.relationship.is_some();
            let facts = if inspected {
                Some(external::inspect(&html)?)
            } else {
                None
            };
            let document = document_source(
                &root,
                path,
                &input,
                &html,
                metadata.provenance.as_ref(),
                facts.as_ref(),
                &files,
                &mut references,
            )?;
            if let Some(facts) = &facts
                && runnable
            {
                external::links::validate(&facts.links)?;
                if !facts.static_exclusions.is_empty() {
                    return Err(format!(
                        "runnable source requires unsupported behavior: {:?}",
                        facts.static_exclusions
                    ));
                }
            }
            let mut reference_document = None;
            let mut reference_provenance = "None".to_string();
            if let Some(rel) = &metadata.relationship {
                if !matches!(rel.kind.as_str(), "match" | "mismatch") {
                    return Err("relationship.kind must be match or mismatch".into());
                }
                let source_relations =
                    external::relationships(facts.as_ref().expect("relationship source parsed"))?;
                if source_relations.len() != 1 || source_relations[0].0 != rel.kind {
                    return Err("relationship contradicts active source relationship".into());
                }
                let href = &source_relations[0].1;
                external::links::reference_filename(href)?;
                let ref_path = reference(path, &rel.input, &files)?;
                let sibling = input
                    .rsplit_once('/')
                    .map_or_else(|| href.clone(), |(p, _)| format!("{p}/{href}"));
                if ref_path != sibling {
                    return Err("relationship target contradicts same-directory source href".into());
                }
                match (&metadata.provenance, &rel.provenance) {
                    (Some(p), Some(r)) => {
                        let expected = p
                            .path
                            .rsplit_once('/')
                            .map_or_else(|| href.clone(), |(parent, _)| format!("{parent}/{href}"));
                        if r.repository != p.repository
                            || r.revision != p.revision
                            || r.path != expected
                        {
                            return Err("relationship upstream target/pin contradiction".into());
                        }
                        reference_provenance = format!("Some({})", provenance(r));
                    }
                    (None, None) => {}
                    _ => {
                        return Err(
                            "test/reference provenance must both be upstream or both local".into(),
                        );
                    }
                }
                let bytes = fs::read(root.join(&ref_path)).map_err(|e| e.to_string())?;
                std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                let ref_facts = external::inspect(&bytes)?;
                if runnable {
                    external::links::validate(&ref_facts.links)?;
                    if !external::relationships(&ref_facts)?.is_empty()
                        || !ref_facts.static_exclusions.is_empty()
                    {
                        return Err("reference chains/readiness/scripts are unsupported".into());
                    }
                    if selections.dom.is_some()
                        || selections.layout.is_some()
                        || selections.canvas.is_some()
                        || selections.styles.len() != 1
                        || selections.styles[0].property != "background-color"
                        || !matches!(selections.styles[0].selection, FamilyMetadata::Compare {})
                    {
                        return Err(
                            "relationship requires one present-target background-color observation"
                                .into(),
                        );
                    }
                }
                reference_document = Some(document_source(
                    &root,
                    path,
                    &ref_path,
                    &bytes,
                    rel.provenance.as_ref(),
                    Some(&ref_facts),
                    &files,
                    &mut references,
                )?);
                references.push(ref_path);
            } else if runnable
                && let Some(facts) = &facts
                && !external::relationships(facts)?.is_empty()
            {
                return Err("active relationship requires explicit relationship metadata".into());
            }
            let upstream = match &metadata.upstream_assertion {
                None => "None".into(),
                Some(u) => {
                    reason(&u.unsupported_reason)?;
                    if !matches!(u.form.as_str(), "visual_reftest" | "testharness") {
                        return Err("unsupported upstream assertion form declaration".into());
                    }
                    format!(
                        "Some(UpstreamAssertion {{ form: {}, unsupported_reason: {}, reference: {reference_provenance} }})",
                        literal(&u.form),
                        literal(&u.unsupported_reason)
                    )
                }
            };
            let kind = match &metadata.classification {
                ClassificationMetadata::Runnable {} => {
                    if metadata.requires_javascript {
                        return Err("requires_javascript: runnable fixtures must not require page JavaScript".into());
                    }
                    let independent = match (&metadata.expectation, &metadata.expected) {
                        (None, None) => None,
                        (Some(disposition), Some(expected)) => {
                            let disposition = match disposition {
                                ExpectationMetadata::Match {} => "Expectation::Match".into(),
                                ExpectationMetadata::KnownFailure { reason: text } => {
                                    reason(text)?;
                                    format!(
                                        "Expectation::KnownFailure {{ reason: {} }}",
                                        literal(text)
                                    )
                                }
                            };
                            let expected = match expected {
                                ExpectedMetadata::Addressing { .. }
                                | ExpectedMetadata::Networking { .. }
                                | ExpectedMetadata::Images { .. }
                                | ExpectedMetadata::Assembly { .. }
                                | ExpectedMetadata::Interaction { .. } => {
                                    return Err(
                                        "addressing expectation requires addressing input".into()
                                    );
                                }
                                ExpectedMetadata::Canvas { rgb8 } => {
                                    format!("Expected::Canvas(CanvasColor({rgb8:?}))")
                                }
                                ExpectedMetadata::Projection {
                                    path: expected_path,
                                } => {
                                    let p = reference(path, expected_path, &files)?;
                                    if !p.ends_with(".expected.json") {
                                        return Err(
                                            "expected.path: expected an .expected.json file".into(),
                                        );
                                    }
                                    let bytes =
                                        fs::read(root.join(&p)).map_err(|e| e.to_string())?;
                                    std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                                    references.push(p.clone());
                                    format!("Expected::Projection({})", embedded(&p, true))
                                }
                            };
                            Some(format!(
                                "IndependentExpectation {{ expected: {expected}, disposition: {disposition} }}"
                            ))
                        }
                        _ => {
                            return Err("expected and expectation must be declared together".into());
                        }
                    };
                    let checks = if let Some(reference) = reference_document {
                        let kind = if metadata.relationship.as_ref().unwrap().kind == "match" {
                            "Match"
                        } else {
                            "Mismatch"
                        };
                        format!(
                            "Checks::Reference {{ kind: RelationshipKind::{kind}, reference: {reference}, independent: {} }}",
                            independent.map_or("None".into(), |v| format!("Some({v})"))
                        )
                    } else {
                        format!(
                            "Checks::Independent({})",
                            independent.ok_or(
                                "expectation: required for runnable fixture without relationship"
                            )?
                        )
                    };
                    format!("FixtureKind::Runnable {{ checks: {checks} }}")
                }
                ClassificationMetadata::Unsupported { reason: text }
                | ClassificationMetadata::Skipped { reason: text } => {
                    if metadata.expectation.is_some() || metadata.expected.is_some() {
                        return Err("classification: excluded fixtures must not declare expectation or expected data".into());
                    }
                    reason(text)?;
                    let variant = if matches!(
                        metadata.classification,
                        ClassificationMetadata::Unsupported { .. }
                    ) {
                        "Unsupported"
                    } else {
                        "Skipped"
                    };
                    format!("FixtureKind::{variant} {{ reason: {} }}", literal(text))
                }
            };
            Ok((
                metadata.id.clone(),
                format!(
                    "Fixture {{ id: TestId({}), input: crate::model::FixtureInput::Phases {{ document: {document}, request: {request} }}, upstream: {upstream}, metadata_source: {}, requires_javascript: {}, kind: {kind} }}",
                    literal(&metadata.id),
                    literal(&format!("fixtures/{path}")),
                    metadata.requires_javascript
                ),
                references,
            ))
        };
        let (id, initializer, references) =
            compile().map_err(|e| format!("fixtures/{path}: {e}"))?;
        if let Some((previous, _)) = fixtures.insert(id.clone(), (path, initializer)) {
            return Err(format!(
                "fixtures/{path}: duplicate id {id:?}, first declared in fixtures/{previous}"
            ));
        }
        referenced.extend(references);
    }
    for path in &files {
        if (path.ends_with(".html")
            || path.ends_with(".css")
            || path.ends_with(".expected.json")
            || path.ends_with(".assembly.snap")
            || path.ends_with(".interaction.snap")
            || (path.starts_with("images/") && !path.ends_with(".fixture.json")))
            && !referenced.contains(path)
        {
            return Err(format!("fixtures/{path}: orphan fixture input/expectation"));
        }
    }
    Ok(format!(
        "// Generated by build.rs; fixture metadata is the source of truth.\nconst GENERATED_FIXTURES: &[Fixture] = &[\n{}\n];\n",
        fixtures
            .values()
            .map(|(_, source)| format!("{source},"))
            .collect::<Vec<_>>()
            .join("\n")
    ))
}

fn compile_addressing(
    root: &Path,
    path: &str,
    metadata: &FixtureMetadata,
    case: &addressing_input::AddressingCase,
    files: &BTreeSet<String>,
) -> Result<(String, String, Vec<String>), String> {
    case.validate()?;
    if metadata.input.is_some()
        || metadata.observations.is_some()
        || metadata.provenance.is_some()
        || metadata.upstream_assertion.is_some()
        || metadata.relationship.is_some()
    {
        return Err(
            "addressing input cannot contain phase inputs/observations or reference relationships"
                .into(),
        );
    }
    let mut references = Vec::new();
    let mut assets = BTreeMap::new();
    for (name, extension) in case.assets() {
        let asset = reference(path, name, files)?;
        if !asset.ends_with(extension) {
            return Err(format!("asset {name:?}: expected {extension}"));
        }
        let bytes = fs::read(root.join(&asset)).map_err(|e| e.to_string())?;
        std::str::from_utf8(&bytes).map_err(|e| format!("asset {name:?}: expected UTF-8: {e}"))?;
        references.push(asset.clone());
        assets.insert(name, asset);
    }
    let kind = match &metadata.classification {
        ClassificationMetadata::Runnable {} => {
            if metadata.requires_javascript {
                return Err("runnable addressing fixture requires JavaScript".into());
            }
            let disposition = match metadata
                .expectation
                .as_ref()
                .ok_or("expectation: required")?
            {
                ExpectationMetadata::Match {} => "Expectation::Match".to_string(),
                ExpectationMetadata::KnownFailure { reason: text } => {
                    reason(text)?;
                    format!("Expectation::KnownFailure {{ reason: {} }}", literal(text))
                }
            };
            let ExpectedMetadata::Addressing { path: expected } =
                metadata.expected.as_ref().ok_or("expected: required")?
            else {
                return Err("addressing input requires an addressing expectation".into());
            };
            let expected = reference(path, expected, files)?;
            if !expected.ends_with(".expected.json") {
                return Err("expected: expected an .expected.json file".into());
            }
            references.push(expected.clone());
            format!(
                "FixtureKind::Runnable {{ checks: Checks::Independent(IndependentExpectation {{ expected: Expected::Addressing({}), disposition: {disposition} }}) }}",
                embedded(&expected, true)
            )
        }
        ClassificationMetadata::Unsupported { reason: text }
        | ClassificationMetadata::Skipped { reason: text } => {
            if metadata.expected.is_some() || metadata.expectation.is_some() {
                return Err("excluded addressing fixtures must omit expectations".into());
            }
            reason(text)?;
            let variant = if matches!(
                metadata.classification,
                ClassificationMetadata::Unsupported { .. }
            ) {
                "Unsupported"
            } else {
                "Skipped"
            };
            format!("FixtureKind::{variant} {{ reason: {} }}", literal(text))
        }
    };
    let assets = assets
        .iter()
        .map(|(name, path)| format!("({}, {})", literal(name), embedded(path, true)))
        .collect::<Vec<_>>()
        .join(",");
    Ok((
        metadata.id.clone(),
        format!(
            "Fixture {{ id: TestId({}), input: crate::model::FixtureInput::Addressing(crate::addressing::AddressingInput {{ declaration: {}, assets: &[{assets}] }}), upstream: None, metadata_source: {}, requires_javascript: {}, kind: {kind} }}",
            literal(&metadata.id),
            embedded(path, true),
            literal(&format!("fixtures/{path}")),
            metadata.requires_javascript,
        ),
        references,
    ))
}

fn compile_networking(
    root: &Path,
    path: &str,
    metadata: &FixtureMetadata,
    case: &networking_input::NetworkingCase,
    files: &BTreeSet<String>,
) -> Result<(String, String, Vec<String>), String> {
    case.validate()?;
    if metadata.input.is_some()
        || metadata.observations.is_some()
        || metadata.addressing.is_some()
        || metadata.provenance.is_some()
        || metadata.upstream_assertion.is_some()
        || metadata.relationship.is_some()
    {
        return Err(
            "networking cannot contain phase/addressing inputs, provenance or relationships".into(),
        );
    }
    let mut references = Vec::new();
    let kind = match &metadata.classification {
        ClassificationMetadata::Runnable {} => {
            if metadata.requires_javascript
                || !matches!(case, networking_input::NetworkingCase::Fetch { .. })
            {
                return Err("runnable networking fixture requires no-JS fetch input".into());
            }
            let disposition = match metadata
                .expectation
                .as_ref()
                .ok_or("expectation: required")?
            {
                ExpectationMetadata::Match {} => "Expectation::Match".to_string(),
                ExpectationMetadata::KnownFailure { reason: text } => {
                    reason(text)?;
                    format!("Expectation::KnownFailure {{ reason: {} }}", literal(text))
                }
            };
            let ExpectedMetadata::Networking { path: expected } =
                metadata.expected.as_ref().ok_or("expected: required")?
            else {
                return Err("networking requires a networking expectation".into());
            };
            let expected = reference(path, expected, files)?;
            if !expected.ends_with(".expected.json") {
                return Err("expected: expected .expected.json".into());
            }
            let bytes = bounds::read(&root.join(&expected), bounds::EXPECTATION)?;
            std::str::from_utf8(&bytes).map_err(|_| "expected: UTF-8 required")?;
            references.push(expected.clone());
            format!(
                "FixtureKind::Runnable {{ checks: Checks::Independent(IndependentExpectation {{ expected: Expected::Networking({}), disposition: {disposition} }}) }}",
                embedded(&expected, true)
            )
        }
        ClassificationMetadata::Unsupported { reason: text }
        | ClassificationMetadata::Skipped { reason: text } => {
            reason(text)?;
            if metadata.expected.is_some() || metadata.expectation.is_some() {
                return Err("excluded networking fixture must omit expectations".into());
            }
            let variant = if matches!(
                metadata.classification,
                ClassificationMetadata::Unsupported { .. }
            ) {
                "Unsupported"
            } else {
                "Skipped"
            };
            format!("FixtureKind::{variant} {{ reason: {} }}", literal(text))
        }
    };
    Ok((
        metadata.id.clone(),
        format!(
            "Fixture {{ id: TestId({}), input: crate::model::FixtureInput::Networking(crate::networking::NetworkingInput {{ declaration: {} }}), upstream: None, metadata_source: {}, requires_javascript: {}, kind: {kind} }}",
            literal(&metadata.id),
            embedded(path, true),
            literal(&format!("fixtures/{path}")),
            metadata.requires_javascript
        ),
        references,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssemblyMetadata {
    version: u8,
    entry: String,
    routes: Vec<AssemblyRoute>,
    opposed_completion: Option<OpposedCompletion>,
    snapshot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpposedCompletion {
    first: String,
    second: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum AssemblyRoute {
    Html {
        path: String,
        status: u16,
        body: String,
    },
    Css {
        path: String,
        status: u16,
        body: String,
    },
    Redirect {
        path: String,
        purpose: assembly_input::Purpose,
        status: u16,
        location: String,
    },
}

fn compile_interaction(
    root: &Path,
    path: &str,
    metadata: &FixtureMetadata,
    case: &InteractionMetadata,
    files: &BTreeSet<String>,
) -> Result<(String, String, Vec<String>), String> {
    if metadata.requires_javascript
        || metadata.observations.is_some()
        || metadata.addressing.is_some()
        || metadata.networking.is_some()
        || metadata.assembly.is_some()
        || metadata.images.is_some()
        || metadata.provenance.is_some()
        || metadata.upstream_assertion.is_some()
        || metadata.relationship.is_some()
        || !matches!(metadata.classification, ClassificationMetadata::Runnable {})
        || !matches!(metadata.expectation, Some(ExpectationMetadata::Match {}))
    {
        return Err("invalid interaction declaration".into());
    }
    let Some(ExpectedMetadata::Interaction { path: snapshot }) = &metadata.expected else {
        return Err("interaction snapshot required".into());
    };
    let mut references = Vec::new();
    let mut asset = |name: &str, suffix: &str, limit: usize, text: bool| {
        let p = reference(path, name, files)?;
        if !p.ends_with(suffix) {
            return Err(format!("invalid interaction asset {name:?}"));
        }
        let bytes = bounds::read(&root.join(&p), limit)?;
        std::str::from_utf8(&bytes).map_err(|_| "interaction asset must be UTF-8")?;
        let source = embedded(&p, text);
        references.push(p);
        Ok(source)
    };
    let html = asset(
        metadata
            .input
            .as_deref()
            .ok_or("interaction HTML required")?,
        ".html",
        16 * 1024,
        false,
    )?;
    let response = match &case.response {
        Some(name) => format!("Some({})", asset(name, ".html", 16 * 1024, false)?),
        None => "None".into(),
    };
    let expected = asset(snapshot, ".interaction.snap", 64 * 1024, true)?;
    let commands = serde_json::to_string(&case.commands).map_err(|e| e.to_string())?;
    if commands.len() > 4096 {
        return Err("interaction command budget exceeded".into());
    }
    let id = &metadata.id;
    Ok((
        id.clone(),
        format!(
            "Fixture {{ id: TestId({id:?}),
            input: crate::model::FixtureInput::Interaction(crate::interaction::Input {{
                html: {html}, commands: {commands:?}, response: {response}
            }}),
            upstream: None, metadata_source: {:?}, requires_javascript: false,
            kind: FixtureKind::Runnable {{ checks: Checks::Independent(IndependentExpectation {{
                expected: Expected::Interaction({expected}), disposition: Expectation::Match
            }}) }}
        }}",
            format!("fixtures/{path}"),
        ),
        references,
    ))
}

fn compile_assembly(
    root: &Path,
    path: &str,
    metadata: &FixtureMetadata,
    case: &AssemblyMetadata,
    files: &BTreeSet<String>,
    declaration: &[u8],
) -> Result<(String, String, Vec<String>), String> {
    use assembly_input as aj;
    let id = &metadata.id;
    if !aj::IDS.contains(&id.as_str())
        || path != format!("{id}/page.fixture.json")
        || case.version != 1
        || metadata.input.is_some()
        || metadata.observations.is_some()
        || metadata.addressing.is_some()
        || metadata.networking.is_some()
        || metadata.provenance.is_some()
        || metadata.upstream_assertion.is_some()
        || metadata.relationship.is_some()
        || metadata.requires_javascript
        || !matches!(metadata.classification, ClassificationMetadata::Runnable {})
        || !matches!(metadata.expectation, Some(ExpectationMetadata::Match {}))
        || !(1..=aj::ROUTES).contains(&case.routes.len())
    {
        return Err("invalid assembly identity, classification or declaration".into());
    }
    let Some(ExpectedMetadata::Assembly { path: expected }) = &metadata.expected else {
        return Err("assembly expectation required".into());
    };
    let embed = |path: &str, bytes: &[u8], text: bool| {
        format!(
            "crate::assembly::input::Embedded {{ source: {}, sha256: {}, content: {} }}",
            literal(&format!("fixtures/{path}")),
            literal(&external::sha256(bytes)),
            embedded(path, text)
        )
    };
    let mut referenced = Vec::new();
    let mut asset = |name: &str, suffix: &str, max: usize, text: bool| {
        let source = reference(path, name, files)?;
        if !source.ends_with(suffix) || !aj::valid_source(id, &format!("fixtures/{source}")) {
            return Err(format!("invalid assembly asset {name:?}"));
        }
        let bytes = bounds::read(&root.join(&source), max)?;
        std::str::from_utf8(&bytes).map_err(|_| "assembly asset is not UTF-8")?;
        let embedded = embed(&source, &bytes, text);
        referenced.push(source);
        Ok::<_, String>((embedded, bytes.len()))
    };
    let (expected, _) = asset(expected, ".expected.json", aj::EXPECTATION, true)?;
    let (snapshot, _) = asset(&case.snapshot, ".assembly.snap", aj::SNAPSHOT, true)?;
    let mut endpoints = BTreeMap::new();
    let mut redirects = 0;
    let mut total = 0;
    let mut routes = Vec::new();
    for route in &case.routes {
        let (path, html, css_ok, reply) = match route {
            AssemblyRoute::Html {
                path,
                status: 200,
                body,
            } => {
                let (body, len) = asset(body, ".html", aj::BODY, false)?;
                total += len;
                (path, true, false, format!("Reply::Html({body})"))
            }
            AssemblyRoute::Css {
                path,
                status: status @ (200 | 404),
                body,
            } => {
                let (body, len) = asset(body, ".css", aj::BODY, false)?;
                total += len;
                let label = if *status == 200 { "Ok" } else { "NotFound" };
                (
                    path,
                    false,
                    *status == 200,
                    format!("Reply::Css {{ status: CssStatus::{label}, body: {body} }}"),
                )
            }
            AssemblyRoute::Redirect {
                path,
                purpose,
                status: status @ (302 | 307),
                location,
            } if *purpose != aj::Purpose::Image && aj::location(location) => {
                redirects += 1;
                let label = if *status == 302 {
                    "Found"
                } else {
                    "TemporaryRedirect"
                };
                (
                    path,
                    *purpose == aj::Purpose::Html,
                    false,
                    format!(
                        "Reply::Redirect {{ purpose: Purpose::{purpose:?}, status: RedirectStatus::{label}, location: {} }}",
                        literal(location)
                    ),
                )
            }
            _ => return Err("invalid assembly route or Location".into()),
        };
        if !aj::wire_path(path) || endpoints.insert(path.as_str(), (html, css_ok)).is_some() {
            return Err("invalid or duplicate assembly route".into());
        }
        routes.push(format!(
            "Route {{ path: {}, reply: {reply} }}",
            literal(path)
        ));
    }
    if redirects > 1
        || total > aj::BODY_TOTAL
        || !endpoints
            .get(case.entry.as_str())
            .is_some_and(|entry| entry.0)
        || case
            .routes
            .iter()
            .filter(|r| matches!(r, AssemblyRoute::Html { .. }))
            .count()
            != 1
    {
        return Err("invalid assembly entry or route budget".into());
    }
    let opposed = match &case.opposed_completion {
        None if !aj::schedules(id) => "None".into(),
        Some(pair)
            if aj::schedules(id)
                && pair.first != pair.second
                && [&pair.first, &pair.second]
                    .into_iter()
                    .all(|p| endpoints.get(p.as_str()).is_some_and(|entry| entry.1)) =>
        {
            format!(
                "Some(({}, {}))",
                literal(&pair.first),
                literal(&pair.second)
            )
        }
        _ => return Err("invalid opposed completion pair".into()),
    };
    let declaration = embed(path, declaration, true);
    Ok((
        id.clone(),
        format!(
            "Fixture {{ id: TestId({}), input: {{ use crate::assembly::input::*;
        crate::model::FixtureInput::Assembly(AssemblyInput {{ entry: {}, routes: &[{}],
        opposed_completion: {opposed}, declaration: {declaration}, snapshot: {snapshot} }}) }},
        upstream: None, metadata_source: {}, requires_javascript: false,
        kind: FixtureKind::Runnable {{ checks: Checks::Independent(IndependentExpectation {{
        expected: Expected::Assembly({expected}), disposition: Expectation::Match }}) }} }}",
            literal(id),
            literal(&case.entry),
            routes.join(","),
            literal(&format!("fixtures/{path}"))
        ),
        referenced,
    ))
}

fn compile_images(
    root: &Path,
    path: &str,
    metadata: &FixtureMetadata,
    case: &Images,
    files: &BTreeSet<String>,
    declaration: &[u8],
) -> Result<(String, String, Vec<String>), String> {
    use assembly_input as aj;
    let id = &metadata.id;
    if !images_input::IDS.contains(&id.as_str())
        || path != format!("{id}/page.fixture.json")
        || case.version != 1
        || metadata.input.is_some()
        || metadata.observations.is_some()
        || metadata.addressing.is_some()
        || metadata.networking.is_some()
        || metadata.provenance.is_some()
        || metadata.upstream_assertion.is_some()
        || metadata.relationship.is_some()
        || metadata.requires_javascript
        || !matches!(metadata.classification, ClassificationMetadata::Runnable {})
        || !matches!(metadata.expectation, Some(ExpectationMetadata::Match {}))
        || !(1..=aj::ROUTES).contains(&case.routes.len())
    {
        return Err("invalid images identity, classification or declaration".into());
    }
    let Some(ExpectedMetadata::Images { path: expected }) = &metadata.expected else {
        return Err("images expectation required".into());
    };
    if expected != "page.expected.json"
        || case.html != "page.html"
        || case.snapshot != "page.images.snap"
        || !aj::wire_path(&case.entry)
        || case.gate != (id == "images/simple-png")
        || !(1..=8).contains(&case.targets.len())
        || case.targets.iter().collect::<BTreeSet<_>>().len() != case.targets.len()
        || case.targets.iter().any(|t| !aj::fragment(t))
    {
        return Err("invalid image assets or targets".into());
    }
    let embed = |path: &str, bytes: &[u8], text: bool| {
        format!(
            "crate::assembly::input::Embedded {{ source: {}, sha256: {}, content: {} }}",
            literal(&format!("fixtures/{path}")),
            literal(&external::sha256(bytes)),
            embedded(path, text)
        )
    };
    let mut referenced = Vec::new();
    let mut asset = |name: &str, suffix: &str, max: usize, text: bool| {
        let source = reference(path, name, files)?;
        if !source.ends_with(suffix) || !aj::valid_source(id, &format!("fixtures/{source}")) {
            return Err(format!("invalid images asset {name:?}"));
        }
        let bytes = bounds::read(&root.join(&source), max)?;
        std::str::from_utf8(&bytes).map_err(|_| "images asset is not UTF-8")?;
        let embedded = embed(&source, &bytes, text);
        referenced.push(source);
        Ok::<_, String>((embedded, bytes.len()))
    };
    let (expected, _) = asset(expected, ".expected.json", aj::EXPECTATION, true)?;
    let (snapshot, _) = asset(&case.snapshot, ".images.snap", images_input::SNAPSHOT, true)?;
    let (html, mut total) = asset(&case.html, ".html", aj::BODY, false)?;
    let mut routes = vec![format!(
        "Route{{path:{:?},reply:Reply::Html({html})}}",
        case.entry
    )];
    let mut paths = BTreeSet::from([&case.entry]);
    let mut redirects = 0;
    for route in &case.routes {
        let (path, reply) = match route {
            ImageRoute::Body {
                path,
                status,
                mime,
                bytes,
                short,
            } if matches!(status, 200 | 404)
                && matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/gif")
                && (1..=aj::BODY).contains(&bytes.len())
                && (!short || (*status == 200 && id == "images/fetch-failure")) =>
            {
                total = total
                    .checked_add(bytes.len())
                    .ok_or("image budget overflow")?;
                (
                    path,
                    format!(
                        "Reply::Image{{status:{status},mime:{mime:?},bytes:&{bytes:?},short:{short}}}"
                    ),
                )
            }
            ImageRoute::Redirect {
                path,
                status,
                location,
            } if matches!(status, 302 | 307) && aj::location(location) => {
                redirects += 1;
                let label = if *status == 302 {
                    "Found"
                } else {
                    "TemporaryRedirect"
                };
                let target = location.split('#').next().unwrap();
                let resolved = if target.starts_with('/') {
                    target.to_owned()
                } else {
                    format!(
                        "{}/{target}",
                        path.rsplit_once('/').ok_or("image redirect path")?.0
                    )
                };
                if !case
                    .routes
                    .iter()
                    .any(|r| matches!(r,ImageRoute::Body{path,short:false,..} if path==&resolved))
                {
                    return Err("missing image redirect target".into());
                }
                (
                    path,
                    format!(
                        "Reply::Redirect{{purpose:Purpose::Image,status:RedirectStatus::{label},location:{location:?}}}"
                    ),
                )
            }
            _ => return Err("invalid image response".into()),
        };
        if !aj::wire_path(path) || !paths.insert(path) {
            return Err("invalid or duplicate image path".into());
        }
        routes.push(format!("Route{{path:{path:?},reply:{reply}}}"));
    }
    if redirects > 1
        || routes.len() > aj::ROUTES
        || routes.len() - redirects > 3
        || total > aj::BODY_TOTAL
    {
        return Err("image budget exceeded".into());
    }
    let declaration = embed(path, declaration, true);
    let entry = &case.entry;
    let targets = &case.targets;
    let gate = case.gate;
    let routes = routes.join(",");
    Ok((id.clone(),format!(
        "Fixture {{ id: TestId({id:?}), input: {{ use crate::assembly::input::*;
        crate::model::FixtureInput::Images(crate::images::Input{{targets:&{targets:?},gate:{gate}, http:AssemblyInput {{ entry:{entry:?},routes:&[{routes}],
        opposed_completion: None, declaration: {declaration}, snapshot: {snapshot} }} }}) }},
        upstream: None, metadata_source: {}, requires_javascript: false,
        kind: FixtureKind::Runnable {{ checks: Checks::Independent(IndependentExpectation {{
        expected: Expected::Images({expected}), disposition: Expectation::Match }}) }} }}",
        literal(&format!("fixtures/{path}"))),referenced))
}
