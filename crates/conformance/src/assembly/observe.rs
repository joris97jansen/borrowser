use super::{error, execute::owned_url, input};
use crate::{
    model::HarnessError,
    projection::{
        self, BorderBox, DomNode, Observation, ObservationRequest, Request, StyleField,
        StyleProperty, StyleValue, TargetValue,
    },
};
use addressing::BrowserUrl;
use browser::tab::{
    CompletedPageFrame, CssReferenceOutcome, HtmlReferenceOutcome, MediaFact,
    StylesheetFetchOutcome, StylesheetHrefOutcome, StylesheetResponseEvidence,
    StylesheetResponseRejection, StylesheetSource,
};
use css::resource_references::{CssReferenceDisposition, CssResourceRole};
use html::{Node, internal::Id};
use serde::{Deserialize, Serialize};
use std::net::SocketAddrV4;

type Result<T> = std::result::Result<T, HarnessError>;

fn present_option<'de, D, T>(input: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(input)
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct AssemblyFacts {
    lifecycle: Lifecycle,
    document_response: Response,
    decode: Decode,
    dom: DomNode,
    address: Address,
    discovery: Discovery,
    stylesheets: Vec<Sheet>,
    style: Vec<StyledValue>,
    render_work: RenderWork,
    render: Render,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Lifecycle {
    phase: String,
    tree: String,
    addressing: String,
    mode: String,
    parser_diagnostics: Diagnostics,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Diagnostics {
    state: String,
    count: u64,
    exact: bool,
    #[serde(deserialize_with = "present_option")]
    producer_dropped: Option<u64>,
    producer_omitted: bool,
    formatter_omitted: usize,
    entries: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Diagnostic {
    code: String,
    detail: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Decode {
    encoding: String,
    eof: bool,
    normalized_bytes: usize,
    invalid_utf8: u64,
    incomplete_utf8: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Url {
    authority: String,
    path: String,
    #[serde(deserialize_with = "present_option")]
    query: Option<String>,
    #[serde(deserialize_with = "present_option")]
    fragment: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Hop {
    from: Url,
    status: u16,
    to: Url,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Response {
    original: Url,
    final_url: Url,
    status: u16,
    mime: String,
    charset: String,
    declared_bytes: u64,
    delivered_bytes: usize,
    redirects: Vec<Hop>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Address {
    document: Url,
    fallback: Url,
    active: Url,
    origin: String,
    selection: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Discovery {
    sheets: Vec<Candidate>,
    scripts: Vec<Url>,
    imports: Vec<Import>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Import {
    owner: usize,
    authored: String,
    outcome: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Candidate {
    owner: usize,
    kind: String,
    #[serde(deserialize_with = "present_option")]
    href: Option<String>,
    #[serde(deserialize_with = "present_option")]
    media: Option<String>,
    #[serde(deserialize_with = "present_option")]
    selected: Option<Url>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Sheet {
    owner: usize,
    order: u32,
    #[serde(deserialize_with = "present_option")]
    issued: Option<Url>,
    #[serde(deserialize_with = "present_option")]
    response: Option<Response>,
    #[serde(deserialize_with = "present_option")]
    response_base: Option<Url>,
    acquisition: String,
    decoding: String,
    #[serde(deserialize_with = "present_option")]
    receipt: Option<String>,
    #[serde(deserialize_with = "present_option")]
    installed: Option<bool>,
    parse: String,
    #[serde(deserialize_with = "present_option")]
    diagnostics: Option<Diagnostics>,
    at_rules: Vec<String>,
    participation: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct StyledValue {
    value: StyleValue,
    source: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct RenderWork {
    style: String,
    layout: String,
    paint: String,
    orchestration: String,
    repaint: String,
    phases: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Fill {
    rect: [f64; 4],
    rgba: [u8; 4],
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Render {
    requested_viewport: [f64; 2],
    layout_viewport_width: f64,
    layout_artifact_source_width: f64,
    output_pixels_per_point: f64,
    boxes: Vec<BorderBox>,
    paint: Vec<Fill>,
    output: Vec<Fill>,
}

impl AssemblyFacts {
    pub(super) fn differences(&self, actual: &Self) -> Vec<&'static str> {
        let mut differences = Vec::new();
        macro_rules! fields {
            ($($name:ident),*) => { $(if self.$name != actual.$name {
                differences.push(stringify!($name));
            })* };
        }
        fields!(
            lifecycle,
            document_response,
            decode,
            dom,
            address,
            discovery,
            stylesheets,
            style,
            render_work,
            render
        );
        differences
    }

    pub(super) fn validate(&self) -> Result<()> {
        validate_dom(&self.dom, 0, &mut 0, &mut 0)?;
        if self.stylesheets.len() > 3
            || self.discovery.sheets.len() > 3
            || self.discovery.scripts.len() > 4
            || self.discovery.imports.len() > 4
            || self.style.len() != 3
            || self.render.boxes.len() > 4
            || self.render.paint.len() > 4
            || self.render.output.len() > 4
            || self.render_work.phases.len() > 4
            || self.document_response.delivered_bytes > input::BODY
            || self.decode.normalized_bytes > input::BODY
            || self.document_response.redirects.len() > 1
            || self.stylesheets.iter().any(|sheet| {
                sheet.at_rules.len() > 16
                    || sheet
                        .response
                        .as_ref()
                        .is_some_and(|r| r.delivered_bytes > input::BODY || r.redirects.len() > 1)
            })
        {
            return Err(inconsistent(
                "semantic observation limit or cardinality mismatch",
            ));
        }
        self.lifecycle
            .parser_diagnostics
            .require_complete(Some(0))?;
        self.document_response.validate()?;
        if self.lifecycle.phase != "Parsed"
            || self.lifecycle.tree != "Final"
            || self.lifecycle.addressing != "Committed"
            || !self.decode.eof
            || self.address.document != self.document_response.final_url
            || self.address.fallback != self.address.document
            || (self.address.selection == "fallback"
                && self.address.active != self.address.fallback)
            || self.address.origin != self.address.document.authority
        {
            return Err(inconsistent("inconsistent accepted document evidence"));
        }
        self.address.active.validate()?;
        for url in &self.discovery.scripts {
            url.validate()?;
        }
        if self.discovery.sheets.len() != self.stylesheets.len() {
            return Err(inconsistent(
                "stylesheet discovery/settlement count mismatch",
            ));
        }
        for (i, (candidate, sheet)) in self
            .discovery
            .sheets
            .iter()
            .zip(&self.stylesheets)
            .enumerate()
        {
            if sheet.order as usize != i + 1
                || candidate.owner != sheet.owner
                || candidate.selected != sheet.issued
                || (candidate.kind == "external") != candidate.href.is_some()
                || (candidate.kind == "external") != candidate.selected.is_some()
                || !matches!(candidate.kind.as_str(), "external" | "inline")
            {
                return Err(inconsistent("inconsistent stylesheet discovery or order"));
            }
            sheet.validate()?;
        }
        for (row, field) in self.style.iter().zip(FIELDS) {
            let Request::Compare(property) = field.property else {
                return Err(inconsistent("required style property unavailable"));
            };
            projection::validate_style_value(property, &row.value)?;
            if !matches!(row.source.as_str(), "ua" | "initial" | "inherited")
                && row
                    .source
                    .strip_prefix("sheet:")
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| self.stylesheets.get(i))
                    .is_none_or(|s| s.participation != "eligible-static-input")
            {
                return Err(inconsistent("invalid computed style provenance"));
            }
        }
        self.render.validate()
    }
}

impl Diagnostics {
    // AJ10 requires complete evidence to establish either presence or absence.
    // HTML reports a drop count. CSS reports a producer omission flag.
    fn require_complete(&self, producer_dropped: Option<u64>) -> Result<()> {
        if self.state != "reported"
            || !self.exact
            || self.count != self.entries.len() as u64
            || self.producer_dropped != producer_dropped
            || self.producer_omitted
            || self.formatter_omitted != 0
            || self.entries.len() > 16
            || self.entries.iter().any(|d| {
                d.code.is_empty()
                    || d.detail.is_empty()
                    || d.code.len() > 256
                    || d.detail.len() > 256
            })
        {
            return Err(inconsistent(
                "required diagnostic evidence incomplete or inconsistent",
            ));
        }
        Ok(())
    }
}

impl Url {
    fn validate(&self) -> Result<()> {
        let path = self.path.strip_suffix('/').unwrap_or(&self.path);
        if self.authority != "fixture_loopback"
            || (self.path != "/" && !input::wire_path(path))
            || self.query.is_some()
            || self.fragment.as_ref().is_some_and(|f| !input::fragment(f))
        {
            return Err(inconsistent("invalid fixture address evidence"));
        }
        Ok(())
    }
}

impl Response {
    fn validate(&self) -> Result<()> {
        self.original.validate()?;
        self.final_url.validate()?;
        let mut current = &self.original;
        for hop in &self.redirects {
            hop.to.validate()?;
            if &hop.from != current || !matches!(hop.status, 302 | 307) {
                return Err(inconsistent("inconsistent redirect evidence"));
            }
            current = &hop.to;
        }
        if current != &self.final_url || self.declared_bytes != self.delivered_bytes as u64 {
            return Err(inconsistent("inconsistent terminal response evidence"));
        }
        Ok(())
    }
}

impl Sheet {
    fn validate(&self) -> Result<()> {
        if let Some(response) = &self.response {
            response.validate()?;
            if self.issued.as_ref() != Some(&response.original) {
                return Err(inconsistent(
                    "stylesheet response without matching issuance",
                ));
            }
        }
        let admitted = match self.acquisition.as_str() {
            "not_applicable"
                if self.issued.is_none()
                    && self.response.is_none()
                    && self.response_base.is_none()
                    && self.receipt.is_none()
                    && self.installed.is_none()
                    && self.decoding == "unicode" =>
            {
                true
            }
            "ready"
                if self.response.as_ref().is_some_and(|r| {
                    r.status == 200 && Some(&r.final_url) == self.response_base.as_ref()
                }) && self.receipt.as_deref() == Some("Done")
                    && self.installed == Some(true)
                    && self.decoding == "finalized" =>
            {
                true
            }
            "rejected_status_404"
                if self.response.as_ref().is_some_and(|r| r.status == 404)
                    && self.response_base.is_none()
                    && self.receipt.is_none()
                    && self.installed.is_none()
                    && self.decoding == "absent" =>
            {
                false
            }
            _ => return Err(inconsistent("inconsistent stylesheet acquisition evidence")),
        };
        match (&self.diagnostics, admitted) {
            (Some(d), true)
                if self.parse == "complete"
                    && matches!(
                        self.participation.as_str(),
                        "eligible-static-input" | "media-deferred"
                    ) =>
            {
                d.require_complete(None)
            }
            (None, false)
                if self.parse == "unavailable"
                    && self.at_rules.is_empty()
                    && self.participation == "unavailable-or-incomplete" =>
            {
                Ok(())
            }
            _ => Err(inconsistent("inconsistent stylesheet parse evidence")),
        }
    }
}

impl Render {
    fn validate(&self) -> Result<()> {
        let valid_rect = |[left, top, right, bottom]: [f64; 4]| {
            [left, top, right, bottom].iter().all(|v| v.is_finite())
                && right >= left
                && bottom >= top
        };
        let valid_fill = |[x, y, width, height]: [f64; 4]| {
            [x, y, width, height].iter().all(|v| v.is_finite()) && width >= 0.0 && height >= 0.0
        };
        if !self
            .requested_viewport
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
            || self.layout_viewport_width != self.requested_viewport[0]
            || self.layout_artifact_source_width != self.layout_viewport_width
            || self.output_pixels_per_point != 1.0
            || self
                .boxes
                .iter()
                .any(|b| !valid_rect([b.left, b.top, b.right, b.bottom]))
            || self
                .paint
                .iter()
                .chain(&self.output)
                .any(|p| !valid_fill(p.rect))
        {
            return Err(inconsistent(
                "inconsistent viewport, pixel scale or retained geometry",
            ));
        }
        Ok(())
    }
}

fn validate_dom(
    node: &DomNode,
    depth: usize,
    visited: &mut usize,
    bytes: &mut usize,
) -> Result<()> {
    *visited += 1;
    if *visited > 128 || depth > 32 {
        return Err(inconsistent("DOM observation limit"));
    }
    let mut add = |value: &str| -> Result<()> {
        *bytes += value.len();
        if *bytes > 8192 {
            return Err(inconsistent("DOM string budget"));
        }
        Ok(())
    };
    let children = match node {
        DomNode::Document { children } | DomNode::Fragment { children } => children,
        DomNode::Doctype {
            name,
            public_id,
            system_id,
        } => {
            add(name)?;
            add(public_id)?;
            add(system_id)?;
            return Ok(());
        }
        DomNode::Text { value } | DomNode::Comment { value } => return add(value),
        DomNode::Element {
            namespace,
            name,
            attributes,
            children,
            template,
        } => {
            add(namespace)?;
            add(name)?;
            if attributes.len() > 32 {
                return Err(inconsistent("DOM attribute budget"));
            }
            for attr in attributes {
                add(&attr.namespace)?;
                add(&attr.name)?;
                add(&attr.prefix)?;
                add(&attr.value)?;
            }
            if let Some(template) = template {
                validate_dom(template, depth + 1, visited, bytes)?;
            }
            children
        }
    };
    for child in children {
        validate_dom(child, depth + 1, visited, bytes)?;
    }
    Ok(())
}

fn inconsistent(detail: &'static str) -> HarnessError {
    error("assembly.observe", detail)
}
fn bounded(text: &str) -> Result<String> {
    if text.len() > 256 {
        return Err(inconsistent("observation string bound"));
    }
    Ok(text.to_owned())
}
fn url(value: &BrowserUrl, port: SocketAddrV4) -> Result<Url> {
    if !owned_url(value, port) {
        return Err(inconsistent("observed authority differs from listener"));
    }
    Ok(Url {
        authority: "fixture_loopback".into(),
        path: bounded(value.path())?,
        query: value.query().map(bounded).transpose()?,
        fragment: value.fragment().map(bounded).transpose()?,
    })
}

fn response(
    r: &net::NetworkResponseInfo,
    bytes: usize,
    listener: SocketAddrV4,
) -> Result<Response> {
    let net::ResponseContentType::Parsed(mime) = r.content_type() else {
        return Err(inconsistent("typed response MIME unavailable"));
    };
    let net::DeclaredContentLength::Value(declared_bytes) = r.declared_content_length() else {
        return Err(inconsistent("response length unavailable"));
    };
    let final_url = &r
        .response_url()
        .and_then(|u| u.as_ref().ok())
        .ok_or_else(|| inconsistent("admitted response URL unavailable"))?
        .url;
    if r.redirect_chain().len() > 1 {
        return Err(inconsistent("redirect report bound"));
    }
    let redirects = r
        .redirect_chain()
        .iter()
        .map(|hop| {
            Ok(Hop {
                from: url(hop.response_url(), listener)?,
                status: hop.status().code(),
                to: url(hop.target_url(), listener)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Response {
        original: url(r.original_url(), listener)?,
        final_url: url(final_url, listener)?,
        status: r
            .status_code()
            .ok_or_else(|| inconsistent("response status unavailable"))?,
        mime: bounded(mime.mime_type())?,
        charset: bounded(
            mime.charset()
                .ok_or_else(|| inconsistent("charset unavailable"))?,
        )?,
        declared_bytes,
        delivered_bytes: bytes,
        redirects,
    })
}

fn diagnostics(
    entries: Vec<Diagnostic>,
    count: u64,
    exact: bool,
    dropped: Option<u64>,
    omitted: bool,
) -> Diagnostics {
    Diagnostics {
        state: "reported".into(),
        count,
        exact,
        producer_dropped: dropped,
        producer_omitted: omitted,
        formatter_omitted: 0,
        entries,
    }
}

const FIELDS: &[StyleField] = &[
    StyleField {
        target: "target",
        property: Request::Compare(StyleProperty::Color),
        name: "color",
    },
    StyleField {
        target: "target",
        property: Request::Compare(StyleProperty::BackgroundColor),
        name: "background-color",
    },
    StyleField {
        target: "target",
        property: Request::Compare(StyleProperty::Display),
        name: "display",
    },
];

fn owner(styles: &[browser::tab::FrameElementStyle], id: Id) -> Result<usize> {
    styles
        .iter()
        .position(|style| style.node_id() == id)
        .ok_or_else(|| inconsistent("DOM owner absent in accepted frame"))
}

fn provenance(
    value: &css::ResolvedStyle,
    property: css::CascadePropertyId,
    sources: &[css::StylesheetSourceId],
) -> Result<String> {
    let value = value
        .get(property)
        .ok_or_else(|| inconsistent("target has no resolved property"))?;
    match value.source() {
        css::ResolvedValueSource::Inherited => Ok("inherited".into()),
        css::ResolvedValueSource::Initial(_) => Ok("initial".into()),
        css::ResolvedValueSource::Winner(winner) => {
            let css::CascadeDeclarationSource::Stylesheet(reference) = winner.source else {
                return Err(inconsistent("unrequested style attribute winner"));
            };
            let source = reference.source_id();
            if source == css::StylesheetSourceId::built_in_user_agent() {
                return Ok("ua".into());
            }
            let order = sources
                .iter()
                .position(|id| *id == source)
                .ok_or_else(|| inconsistent("unknown winning stylesheet source"))?;
            Ok(format!("sheet:{order}"))
        }
        _ => Err(inconsistent("unsupported computed provenance")),
    }
}

fn scan_layout(
    node: layout::RetainedBoxView<'_>,
    target: Id,
    remaining: &mut usize,
    boxes: &mut Vec<BorderBox>,
) -> Result<()> {
    visit(remaining)?;
    let Some(rect) = node.border_box() else {
        return Ok(());
    };
    if node.direct_node_id() == Some(target) {
        if boxes.len() >= 4 {
            return Err(inconsistent("target layout row limit"));
        }
        let [x, y, w, h] = geometry([rect.x, rect.y, rect.width, rect.height])?;
        boxes.push(BorderBox {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        });
    }
    for child in node.children() {
        scan_layout(child, target, remaining, boxes)?;
    }
    Ok(())
}

pub(super) fn visit(remaining: &mut usize) -> Result<()> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| inconsistent("render visit limit"))?;
    Ok(())
}

fn geometry(values: [f32; 4]) -> Result<[f64; 4]> {
    if values.iter().any(|v| !v.is_finite()) || values[2] < 0.0 || values[3] < 0.0 {
        return Err(inconsistent("nonfinite or invalid geometry"));
    }
    Ok(values.map(|v| if v == 0.0 { 0.0 } else { f64::from(v) }))
}

fn scan_paint(
    node: &gfx::paint::PaintNode,
    target: Id,
    remaining: &mut usize,
    fills: &mut Vec<Fill>,
) -> Result<()> {
    visit(remaining)?;
    for item in node.primitives().iter().chain(node.post_primitives()) {
        visit(remaining)?;
        if let gfx::paint::PaintPrimitive::Background(bg) = item
            && bg.source.node_id == target
            && !bg.source.anonymous
        {
            if fills.len() >= 4 {
                return Err(inconsistent("target paint row limit"));
            }
            let r = bg.rect;
            fills.push(Fill {
                rect: geometry([r.x, r.y, r.width, r.height])?,
                rgba: [bg.color.r, bg.color.g, bg.color.b, bg.color.a],
            });
        }
    }
    for child in node.children() {
        scan_paint(child, target, remaining, fills)?;
    }
    Ok(())
}

fn scan_output(
    shape: &egui::Shape,
    clip: egui::Rect,
    paint: &[Fill],
    remaining: &mut usize,
    fills: &mut Vec<Fill>,
) -> Result<()> {
    visit(remaining)?;
    match shape {
        egui::Shape::Vec(children) => {
            for child in children {
                scan_output(child, clip, paint, remaining, fills)?;
            }
        }
        egui::Shape::Rect(rect) if rect.fill.a() == 255 => {
            let r = rect.rect;
            let fill = Fill {
                rect: geometry([r.min.x, r.min.y, r.width(), r.height()])?,
                rgba: rect.fill.to_array(),
            };
            if clip.contains_rect(r) && paint.contains(&fill) {
                if fills.len() >= 4 {
                    return Err(inconsistent("output fill row limit"));
                }
                fills.push(fill);
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn read(
    frame: &CompletedPageFrame<'_>,
    listener: SocketAddrV4,
    requested_viewport: [f64; 2],
) -> Result<(AssemblyFacts, String)> {
    let accepted = frame
        .assembly()
        .map_err(|e| error("assembly.observe", format!("{e:?}")))?;
    let parsed = accepted.parsed_document();
    let projection = projection::from_frame(
        frame,
        ObservationRequest {
            dom: Request::Compare(()),
            styles: FIELDS,
            layout: Request::NotRequested,
            canvas: Request::NotRequested,
        },
    )?;
    let Observation::Observed(dom) = projection.observations.dom else {
        return Err(inconsistent("accepted DOM unavailable"));
    };
    let target =
        find_target(frame.document()).ok_or_else(|| inconsistent("target node missing"))?;
    let styles = accepted.element_styles();
    if styles.len() > 128 {
        return Err(inconsistent("accepted style row limit"));
    }
    let i = owner(styles, target)?;
    let resolved = accepted
        .resolved_style()
        .entries()
        .get(i)
        .ok_or_else(|| inconsistent("resolved style absent"))?;
    let computed = accepted
        .computed_style()
        .entries()
        .get(i)
        .ok_or_else(|| inconsistent("computed style absent"))?;
    if resolved.selector_element_id() != computed.selector_element_id()
        || computed.style() != styles[i].style()
    {
        return Err(inconsistent("accepted style identity mismatch"));
    }
    let evidence = parsed
        .parser_diagnostics()
        .ok_or_else(|| inconsistent("parser diagnostics unavailable"))?;
    if evidence.capture() != &html::internal::DiagnosticCaptureStatus::Complete {
        return Err(inconsistent(
            "HTML producer did not report complete diagnostics",
        ));
    }
    if evidence.retained() > 16 {
        return Err(inconsistent("parser diagnostic observation bound"));
    }
    let parser_diagnostics = diagnostics(
        evidence
            .events()
            .iter()
            .map(|d| Diagnostic {
                code: format!("{:?}", d.code),
                detail: format!("{:?}", d.recovery),
            })
            .collect(),
        evidence.total(),
        evidence.counts_exact(),
        Some(evidence.dropped()),
        evidence.dropped() != 0,
    );

    let decoder = parsed
        .decoder_report()
        .ok_or_else(|| inconsistent("document decoder unavailable"))?;
    let document_response = response(
        accepted
            .document_response()
            .map_err(|_| inconsistent("document response unavailable"))?,
        parsed
            .body_bytes_received()
            .ok_or_else(|| inconsistent("document body evidence unavailable"))?,
        listener,
    )?;
    let addresses = accepted
        .addressing()
        .map_err(|_| inconsistent("addressing unavailable"))?;
    if addresses.origin().is_opaque()
        || !addresses
            .origin()
            .is_same_origin(&addresses.document_url().url_origin())
    {
        return Err(inconsistent("document origin mismatch"));
    }
    let address = Address {
        document: url(addresses.document_url(), listener)?,
        fallback: url(addresses.fallback_base(), listener)?,
        active: url(addresses.active_base(), listener)?,
        origin: "fixture_loopback".into(),
        selection: addresses
            .selected_base()
            .map_or_else(|| "fallback".into(), |base| format!("{:?}", base.outcome())),
    };

    let authored = parsed
        .stylesheet_discovery()
        .map_err(|_| inconsistent("stylesheet discovery failed"))?
        .ok_or_else(|| inconsistent("stylesheet discovery unavailable"))?;
    if authored.records().len() > 3
        || addresses.html_references().len() > 16
        || addresses.css_sources().len() > 3
    {
        return Err(inconsistent("authored reference limit"));
    }
    let mut discovery = Discovery {
        sheets: vec![],
        scripts: vec![],
        imports: vec![],
    };
    for item in authored.records() {
        let (kind, href, media, selected) = match item.source() {
            StylesheetSource::Link(link) => {
                let StylesheetHrefOutcome::Resolved { address, .. } = link.href().outcome() else {
                    return Err(inconsistent("unresolved authored stylesheet link"));
                };
                (
                    "external",
                    link.href().authored(),
                    link.media(),
                    Some(url(address.url(), listener)?),
                )
            }
            StylesheetSource::StyleBlock(block) => ("inline", None, block.media(), None),
            StylesheetSource::StyleAttribute { .. } => {
                return Err(inconsistent("unexpected authored style attribute"));
            }
        };
        let media = match media {
            MediaFact::ActiveSubset(value) => *value,
            MediaFact::DeferredUnsupported(value) => Some(*value),
            _ => return Err(inconsistent("unsupported discovery evidence")),
        };
        discovery.sheets.push(Candidate {
            kind: kind.into(),
            owner: owner(styles, item.source_node())?,
            href: href.map(bounded).transpose()?,
            selected,
            media: media.map(bounded).transpose()?,
        });
    }
    for item in addresses.html_references() {
        if item.kind() == addressing::ResourceKind::Script {
            let HtmlReferenceOutcome::Resolved { address, .. } = item.outcome() else {
                return Err(inconsistent("script reference unavailable"));
            };
            discovery.scripts.push(url(address.url(), listener)?);
        }
    }
    for source in addresses.css_sources() {
        if source.discovery().stats.hit_limit || source.discovery().references.len() > 4 {
            return Err(inconsistent("incomplete or excessive CSS references"));
        }
        for item in &source.discovery().references {
            if item.role == CssResourceRole::StylesheetImport {
                let CssReferenceDisposition::Literal(value) = &item.disposition else {
                    return Err(inconsistent("import literal unavailable"));
                };
                if !matches!(source.outcome(item), CssReferenceOutcome::BlockedContext) {
                    return Err(inconsistent("import disposition changed"));
                }
                discovery.imports.push(Import {
                    owner: owner(styles, source.owner())?,
                    authored: bounded(value.value())?,
                    outcome: "blocked_context".into(),
                });
            }
        }
    }
    let mut stylesheets = Vec::new();
    let mut sources = Vec::new();
    if accepted.stylesheets().entries().len() > 3 {
        return Err(inconsistent("stylesheet slot bound"));
    }
    for entry in accepted.stylesheets().entries() {
        let (order, source) = entry
            .css_coordinates()
            .map_err(|_| inconsistent("stylesheet coordinates unavailable"))?;
        sources.push(source);
        let mut sheet = Sheet {
            owner: owner(styles, entry.owner())?,
            order: order.get(),
            issued: None,
            response: None,
            response_base: entry
                .response_base()
                .map(|base| {
                    url(
                        &base
                            .as_ref()
                            .map_err(|_| inconsistent("invalid stylesheet response base"))?
                            .url,
                        listener,
                    )
                })
                .transpose()?,
            acquisition: "not_applicable".into(),
            decoding: entry.decoding().into(),
            receipt: entry
                .runtime_receipt()
                .map(|receipt| format!("{receipt:?}")),
            installed: entry.installation().map(|install| install.is_ok()),
            parse: entry.completeness().into(),
            diagnostics: None,
            at_rules: vec![],
            participation: entry.participation().into(),
        };
        if let Some(fetch) = entry.fetch() {
            let request = fetch
                .request()
                .ok_or_else(|| inconsistent("stylesheet request unavailable"))?;
            sheet.issued = Some(url(request.original_url(), listener)?);
            let result = fetch
                .result()
                .ok_or_else(|| inconsistent("stylesheet result unavailable"))?;
            let StylesheetResponseEvidence::Selected(r) = result.response() else {
                return Err(inconsistent("selected stylesheet response unavailable"));
            };
            let browser::tab::StylesheetBodyEvidence::Complete(bytes) = result.body() else {
                return Err(inconsistent("complete stylesheet body unavailable"));
            };
            sheet.response = Some(response(r, bytes.len(), listener)?);
            if result.outcome() == StylesheetFetchOutcome::Ready {
                let Some(bus::css_decode::CssDecodeReport::Finalized(report)) =
                    entry.decode_report()
                else {
                    return Err(inconsistent("terminal CSS decoder evidence unavailable"));
                };
                if report.delivered_bytes_processed() != bytes.len()
                    || report.payload_bytes_processed() != bytes.len()
                    || report.bom_bytes_consumed() != 0
                    || report.emitted_utf8_bytes() != bytes.len()
                    || report.replacements().events() != Some(0)
                {
                    return Err(inconsistent("incorrect declared UTF-8 stylesheet decode"));
                }
            }
            sheet.acquisition = match result.outcome() {
                StylesheetFetchOutcome::Ready => "ready",
                StylesheetFetchOutcome::Rejected(StylesheetResponseRejection::HttpStatus(404)) => {
                    "rejected_status_404"
                }
                _ => return Err(inconsistent("unsupported stylesheet acquisition outcome")),
            }
            .into();
        }
        if let Some(parse) = entry.parse() {
            if parse.diagnostics.len() > 16 || parse.stylesheet.rules.len() > 32 {
                return Err(inconsistent("CSS parse evidence bound"));
            }
            sheet.diagnostics = Some(diagnostics(
                parse
                    .diagnostics
                    .iter()
                    .map(|d| Diagnostic {
                        code: d.kind.stable_code().into(),
                        detail: format!("{:?}", d.severity),
                    })
                    .collect(),
                parse.stats.diagnostics_emitted as u64,
                true,
                None,
                parse.diagnostics_omitted(),
            ));
            sheet.at_rules = parse
                .stylesheet
                .rules
                .iter()
                .filter_map(|rule| match rule {
                    css::Rule::At(rule) => Some(css::classify_at_rule(rule).stable_label().into()),
                    _ => None,
                })
                .collect();
        }
        stylesheets.push(sheet);
    }
    let style = projection
        .observations
        .styles
        .into_iter()
        .zip([
            css::CascadePropertyId::Color,
            css::CascadePropertyId::BackgroundColor,
            css::CascadePropertyId::Display,
        ])
        .map(|(field, property)| {
            let Observation::Observed(TargetValue::Present(value)) = field.value else {
                return Err(inconsistent("target computed style evidence unavailable"));
            };
            Ok(StyledValue {
                value,
                source: provenance(resolved.style(), property, &sources)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let trace = accepted.render_trace();
    if trace.semantic_phase_order.len() > 4 {
        return Err(inconsistent("render work phase bound"));
    }
    let render_work = RenderWork {
        style: format!("{:?}", trace.style.kind),
        layout: format!("{:?}", trace.layout.kind),
        paint: format!("{:?}", trace.paint.kind),
        orchestration: format!("{:?}", trace.frame_orchestration.kind),
        repaint: format!("{:?}", trace.repaint_execution.scope),
        phases: trace
            .semantic_phase_order
            .iter()
            .map(|phase| format!("{phase:?}"))
            .collect(),
    };
    let mut boxes = Vec::new();
    let mut paint = Vec::new();
    let mut output = Vec::new();
    scan_layout(accepted.layout().root(), target, &mut 256, &mut boxes)?;
    scan_paint(accepted.paint().tree().root(), target, &mut 256, &mut paint)?;
    let mut remaining = 256;
    for shape in &accepted.output().shapes {
        scan_output(
            &shape.shape,
            shape.clip_rect,
            &paint,
            &mut remaining,
            &mut output,
        )?;
    }

    let facts = AssemblyFacts {
        lifecycle: Lifecycle {
            phase: format!("{:?}", parsed.phase()),
            tree: format!("{:?}", parsed.tree_scope()),
            addressing: format!("{:?}", parsed.address_scope()),
            mode: format!(
                "{:?}",
                parsed
                    .document_mode()
                    .ok_or_else(|| inconsistent("document mode unavailable"))?
            ),
            parser_diagnostics,
        },
        document_response,
        decode: Decode {
            encoding: parsed
                .encoding_decision()
                .ok_or_else(|| inconsistent("document encoding unavailable"))?
                .into(),
            eof: decoder.eof_processed,
            normalized_bytes: evidence.normalized_input_bytes(),
            invalid_utf8: decoder.replacements.invalid_sequences,
            incomplete_utf8: decoder.replacements.incomplete_sequences_at_eof,
        },
        dom,
        address,
        discovery,
        stylesheets,
        style,
        render_work,
        render: Render {
            requested_viewport,
            layout_viewport_width: projection
                .layout_viewport_width
                .ok_or_else(|| inconsistent("accepted layout viewport width unavailable"))?,
            layout_artifact_source_width: projection
                .layout_artifact_source_width
                .ok_or_else(|| inconsistent("retained layout source width unavailable"))?,
            output_pixels_per_point: f64::from(accepted.output().pixels_per_point),
            boxes,
            paint,
            output,
        },
    };
    facts.validate()?;
    let snapshot = accepted
        .snapshot()
        .map_err(|e| error("assembly.snapshot", format!("{e:?}")))?;
    Ok((facts, snapshot))
}

fn find_target(node: &Node) -> Option<Id> {
    if let Node::Element { element } = node
        && element
            .attributes()
            .iter()
            .any(|a| a.local_name() == "id" && a.value() == "target")
    {
        return Some(element.id());
    }
    node.children()?.iter().find_map(find_target)
}

#[cfg(test)]
pub(super) fn required_evidence_witness(actual: AssemblyFacts) {
    for mutate in [
        |facts: &mut AssemblyFacts| facts.lifecycle.parser_diagnostics.formatter_omitted = 1,
        |facts: &mut AssemblyFacts| facts.lifecycle.parser_diagnostics.producer_omitted = true,
        |facts: &mut AssemblyFacts| facts.lifecycle.parser_diagnostics.exact = false,
    ] {
        let mut bad = actual.clone();
        mutate(&mut bad);
        let failure = bad.validate().unwrap_err();
        assert!(failure.detail.contains("required diagnostic evidence"));
        println!("AJ10_INCOMPLETE_PROJECTION {}", failure.detail);
    }
    let mut geometry = actual.render.clone();
    geometry.paint = vec![Fill {
        rect: [30.0, 40.0, 10.0, 5.0],
        rgba: [0, 0, 0, 255],
    }];
    assert!(geometry.validate().is_ok());
    geometry.paint[0].rect = [-30.0, -40.0, -10.0, -5.0];
    assert!(geometry.validate().is_err());
    let mut bad = actual.clone();
    bad.render.layout_artifact_source_width += 1.0;
    let failure = bad.validate().unwrap_err();
    assert!(failure.detail.contains("inconsistent viewport"));
    println!("AJ10_INCONSISTENT_VIEWPORT {}", failure.detail);
}
