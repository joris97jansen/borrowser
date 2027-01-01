//! Read-only observations of one accepted production frame. No retained cache.
pub(crate) mod images;
use super::{PageFrameStatus, Tab, state::DocumentParseStatus};
use crate::rendering::environment::EnvironmentGeneration;
use crate::rendering::{
    RenderFrameExecutionTrace, RetainedPaintArtifactKey, RetainedStyleArtifactKey,
};
use css::{ComputedStyle, StylePhaseOutput, StyledNode};
use html::{Node, internal::Id};
use layout::RetainedLayoutArtifact;
use std::fmt::{self, Write};

pub struct FrameElementStyle {
    node_id: Id,
    style: ComputedStyle,
}
impl FrameElementStyle {
    pub fn node_id(&self) -> Id {
        self.node_id
    }
    pub fn style(&self) -> &ComputedStyle {
        &self.style
    }
}

pub(crate) struct FrameDraft {
    image_trace: gfx::paint::ImageTrace,
    pub(crate) environment_generation: EnvironmentGeneration,
    pub(crate) style_key: RetainedStyleArtifactKey,
    pub(crate) paint_key: RetainedPaintArtifactKey,
    pub(crate) layout: RetainedLayoutArtifact,
    pub(crate) layout_viewport_width: f32,
    styles: Vec<FrameElementStyle>,
}
impl FrameDraft {
    pub(crate) fn from_frame(
        output: &StylePhaseOutput<'_>,
        style_key: RetainedStyleArtifactKey,
        environment_generation: EnvironmentGeneration,
        layout: RetainedLayoutArtifact,
        paint_key: RetainedPaintArtifactKey,
        layout_viewport_width: f32,
        image_trace: gfx::paint::ImageTrace,
    ) -> Self {
        fn collect(node: &StyledNode<'_>, styles: &mut Vec<FrameElementStyle>) {
            if matches!(node.node, Node::Element { .. }) {
                styles.push(FrameElementStyle {
                    node_id: node.node_id,
                    style: node.style.clone(),
                });
            }
            for child in &node.children {
                collect(child, styles);
            }
        }
        let mut styles = Vec::new();
        collect(output.root(), &mut styles);
        Self {
            image_trace,
            environment_generation,
            style_key,
            paint_key,
            layout,
            layout_viewport_width,
            styles,
        }
    }
}

/// The Tab borrow pins the active document, lifecycle and retained artifacts
/// while tooling reads this accepted frame. No assembly cache is retained.
pub struct CompletedPageFrame<'tab> {
    tab: &'tab Tab,
    draft: FrameDraft,
    output: egui::FullOutput,
}
impl<'tab> CompletedPageFrame<'tab> {
    /// Passive evidence from this accepted pass, independent of AJ9 settlement.
    pub fn image_paint_snapshot(&self) -> Option<String> {
        self.draft.image_trace.snapshot()
    }

    pub fn render_trace(&self) -> &RenderFrameExecutionTrace {
        self.tab.last_render_trace.as_ref().expect("accepted frame")
    }

    pub fn document(&self) -> &Node {
        self.tab.page.dom.as_deref().expect("accepted document")
    }
    pub fn element_styles(&self) -> &[FrameElementStyle] {
        &self.draft.styles
    }
    pub fn layout(&self) -> &RetainedLayoutArtifact {
        &self.draft.layout
    }
    pub fn layout_viewport_width(&self) -> f32 {
        self.draft.layout_viewport_width
    }
    pub fn output(&self) -> &egui::FullOutput {
        &self.output
    }

    pub fn assembly(
        &self,
    ) -> Result<StaticPageAssemblyObservation<'_, 'tab>, AssemblyObservationError> {
        StaticPageAssemblyObservation::new(self)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameObservationError {
    IncompleteDocument,
    DocumentChanged,
    Style(css::ComputedStyleResolutionError),
    FrameNotAccepted,
    Discarded,
    InvalidArtifacts,
}

/// A failure to read correlated evidence from an already accepted frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyObservationError {
    Unavailable(AssemblyEvidence),
    Inconsistent(AssemblyEvidence),
    OutputAllocation,
    OutputLimit,
    CounterOverflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssemblyEvidence {
    Document,
    Stylesheets,
    ComputedStyle,
    RenderTrace,
    Layout,
    Paint,
    Output,
}

/// A frame-bound view of the existing producers. Its stylesheet and style
/// references remain pinned by `CompletedPageFrame`'s immutable Tab borrow.
pub struct StaticPageAssemblyObservation<'frame, 'tab> {
    frame: &'frame CompletedPageFrame<'tab>,
    sheets: super::StaticStylesheetObservation<'tab>,
    resolved: &'tab css::ResolvedDocumentStyle,
    computed: &'tab css::ComputedDocumentStyle,
    trace: &'tab RenderFrameExecutionTrace,
    paint: &'tab gfx::paint::PaintArtifact,
}

impl<'frame, 'tab> StaticPageAssemblyObservation<'frame, 'tab> {
    fn new(frame: &'frame CompletedPageFrame<'tab>) -> Result<Self, AssemblyObservationError> {
        use super::load_observation::StaticInputSettlement;
        match frame.tab.static_input_settlement() {
            Ok(StaticInputSettlement::SettledInputsOnly) => {}
            Ok(_) => {
                return Err(AssemblyObservationError::Unavailable(
                    AssemblyEvidence::Document,
                ));
            }
            Err(_) => {
                return Err(AssemblyObservationError::Inconsistent(
                    AssemblyEvidence::Document,
                ));
            }
        }
        if !frame.tab.page.accepts_observed_artifacts(&frame.draft) {
            return Err(AssemblyObservationError::Inconsistent(
                AssemblyEvidence::Layout,
            ));
        }
        let sheets = frame
            .tab
            .static_stylesheet_observation()
            .map_err(|_| AssemblyObservationError::Inconsistent(AssemblyEvidence::Stylesheets))?;
        let (resolved, computed) = frame
            .tab
            .page
            .accepted_style_artifacts(&frame.draft)
            .ok_or(AssemblyObservationError::Inconsistent(
                AssemblyEvidence::ComputedStyle,
            ))?;
        let trace =
            frame
                .tab
                .last_render_trace
                .as_ref()
                .ok_or(AssemblyObservationError::Unavailable(
                    AssemblyEvidence::RenderTrace,
                ))?;
        let paint = frame.tab.page.retained_paint_artifact().ok_or(
            AssemblyObservationError::Unavailable(AssemblyEvidence::Paint),
        )?;
        if frame.output.platform_output.requested_discard() {
            return Err(AssemblyObservationError::Inconsistent(
                AssemblyEvidence::Output,
            ));
        }
        Ok(Self {
            frame,
            sheets,
            resolved,
            computed,
            trace,
            paint,
        })
    }

    pub fn parsed_document(&self) -> super::ParsedDocumentObservation<'_> {
        super::ParsedDocumentObservation::for_fetch_snapshot(self.frame.tab)
    }

    pub fn document_response(&self) -> Result<&net::NetworkResponseInfo, AssemblyObservationError> {
        self.frame
            .tab
            .document_load
            .response
            .as_ref()
            .ok_or(AssemblyObservationError::Unavailable(
                AssemblyEvidence::Document,
            ))
    }

    /// Rich addressing observation discovers HTML/CSS references and may
    /// allocate or fail. Simple current URL/base/origin facts are borrowed
    /// through `parsed_document()` without this discovery pass.
    pub fn addressing(
        &self,
    ) -> Result<super::DocumentAddressObservation<'_>, AssemblyObservationError> {
        self.frame
            .tab
            .observe_document_addressing()
            .map_err(|_| AssemblyObservationError::Inconsistent(AssemblyEvidence::Document))?
            .ok_or(AssemblyObservationError::Unavailable(
                AssemblyEvidence::Document,
            ))
    }

    pub fn stylesheets(&self) -> &super::StaticStylesheetObservation<'_> {
        &self.sheets
    }
    pub fn element_styles(&self) -> &[FrameElementStyle] {
        self.frame.element_styles()
    }
    pub fn resolved_style(&self) -> &css::ResolvedDocumentStyle {
        self.resolved
    }
    pub fn computed_style(&self) -> &css::ComputedDocumentStyle {
        self.computed
    }
    pub fn dependency_evidence(&self) -> crate::page::StyleDependencyEvidence<'_> {
        self.frame.tab.page.style_dependency_evidence()
    }
    pub fn render_trace(&self) -> &RenderFrameExecutionTrace {
        self.trace
    }
    pub fn layout(&self) -> &RetainedLayoutArtifact {
        self.frame.layout()
    }
    pub fn paint(&self) -> &gfx::paint::PaintArtifact {
        self.paint
    }
    pub fn output(&self) -> &egui::FullOutput {
        self.frame.output()
    }

    /// Bounded, redacted internal regression text. Structured accessors above
    /// are the source for programmatic conformance consumers.
    pub fn snapshot(&self) -> Result<String, AssemblyObservationError> {
        const BYTES: usize = 16 * 1024;
        const FOOTER: usize = 512;
        // The fixed computed/render/phase/final records follow the stylesheet
        // rows. Keep this space unavailable to optional rows so a large valid
        // sheet set cannot crowd mandatory accepted-frame evidence out.
        const MANDATORY_TAIL: usize = 4 * 1024;
        const OPTIONAL_HEAD_CAP: usize = BYTES - FOOTER - MANDATORY_TAIL;
        const ROWS: usize = 16;
        let mut out = reserve_snapshot(BYTES)?;
        append(&mut out, BYTES, format_args!("static-page-assembly: 1\n"))?;
        let document = self.parsed_document();
        let response = self.document_response()?;
        let decoder = document
            .decoder_report()
            .ok_or(AssemblyObservationError::Unavailable(
                AssemblyEvidence::Document,
            ))?;
        let addresses =
            self.frame
                .tab
                .page
                .addresses
                .as_ref()
                .ok_or(AssemblyObservationError::Unavailable(
                    AssemblyEvidence::Document,
                ))?;
        let base_selection = addresses.selected_base_facts().map_or(
            "fallback",
            |(_, _, outcome, _)| match outcome {
                crate::page::addressing::BaseOutcome::Resolved => "resolved",
                crate::page::addressing::BaseOutcome::InvalidHref(_) => "invalid-href",
                crate::page::addressing::BaseOutcome::ProhibitedData => "prohibited-data",
                crate::page::addressing::BaseOutcome::ProhibitedJavascript => {
                    "prohibited-javascript"
                }
            },
        );
        append(
            &mut out,
            BYTES,
            format_args!(
                "document-load: response=accepted status={:?} body=complete bytes={} redirects={} response-url={} encoding={} base={} base-differs={} origin={} decoder-eof={} invalid-utf8={} incomplete-utf8-eof={}\n",
                response.status_code(),
                document
                    .body_bytes_received()
                    .ok_or(AssemblyObservationError::Unavailable(
                        AssemblyEvidence::Document
                    ))?,
                response.redirect_chain().len(),
                match response.response_url() {
                    None => "unavailable",
                    Some(Err(_)) => "invalid",
                    Some(Ok(_)) => "parsed",
                },
                document
                    .encoding_decision()
                    .ok_or(AssemblyObservationError::Unavailable(
                        AssemblyEvidence::Document
                    ))?,
                base_selection,
                addresses.active_base_url() != addresses.document_url(),
                if addresses.document_origin().is_opaque() {
                    "opaque"
                } else {
                    "tuple"
                },
                decoder.eof_processed,
                decoder.replacements.invalid_sequences,
                decoder.replacements.incomplete_sequences_at_eof,
            ),
        )?;
        let report = document
            .parser_diagnostics()
            .ok_or(AssemblyObservationError::Unavailable(
                AssemblyEvidence::Document,
            ))?;
        append(
            &mut out,
            BYTES,
            format_args!(
                "document: phase={:?} tree={:?} address={:?} mode={:?} parser-diagnostics={:?} count={} precision={} retained={} producer-dropped={} decoder-final={}\n",
                document.phase(),
                document.tree_scope(),
                document.address_scope(),
                document
                    .document_mode()
                    .ok_or(AssemblyObservationError::Unavailable(
                        AssemblyEvidence::Document
                    ))?,
                document.diagnostic_availability(),
                report.total(),
                if report.counts_exact() {
                    "exact"
                } else {
                    "lower-bound"
                },
                report.retained(),
                report.dropped(),
                decoder.eof_processed
            ),
        )?;
        let sheet_total = self.sheets.entries().len();
        let first_slot = self.sheets.entries().next().map(|entry| entry.slot_id().0);
        append(
            &mut out,
            BYTES,
            format_args!("stylesheets: ua=present author-slots={}\n", sheet_total),
        )?;
        let mut sheet_written = 0usize;
        let mut sheet_admission_closed = false;
        let mut css_diagnostics = 0usize;
        let mut css_diagnostics_shown = 0usize;
        let mut css_producer_omitted_sheets = 0usize;
        for sheet in self.sheets.entries() {
            if let Some(parse) = sheet.parse() {
                css_diagnostics = css_diagnostics
                    .checked_add(parse.diagnostics.len())
                    .ok_or(AssemblyObservationError::CounterOverflow)?;
                css_producer_omitted_sheets = css_producer_omitted_sheets
                    .checked_add(usize::from(parse.diagnostics_omitted()))
                    .ok_or(AssemblyObservationError::CounterOverflow)?;
            }
            if sheet_written >= 64 || sheet_admission_closed {
                continue;
            }
            let (order, _source) = sheet.css_coordinates().map_err(|_| {
                AssemblyObservationError::Inconsistent(AssemblyEvidence::Stylesheets)
            })?;
            let host = sheet.host_eligibility();
            let source = if host.inline_type() == super::InlineType::NotApplicable {
                "external"
            } else {
                "inline"
            };
            let source_offset =
                i128::from(sheet.slot_id().0) - i128::from(first_slot.unwrap_or(sheet.slot_id().0));
            let provenance = if source == "inline" {
                "document-base"
            } else if sheet.response_base().is_some() {
                "final-response-base"
            } else {
                "request-only"
            };
            let acquisition =
                sheet
                    .fetch()
                    .and_then(|entry| entry.result())
                    .map_or("absent", |result| match result.outcome() {
                        crate::stylesheet_fetch::StylesheetFetchOutcome::Ready => "ready",
                        crate::stylesheet_fetch::StylesheetFetchOutcome::Rejected(_) => "rejected",
                        crate::stylesheet_fetch::StylesheetFetchOutcome::Failed(_) => "failed",
                    });
            let installation = match sheet.installation() {
                None => "absent",
                Some(Ok(())) => "installed",
                Some(Err(_)) => "failed",
            };
            let receipt = match sheet.runtime_receipt() {
                None => "absent",
                Some(crate::document_style::CssRuntimeReceipt::Done) => "done",
                Some(crate::document_style::CssRuntimeReceipt::Failed(_)) => "failed",
            };
            let (diagnostic_availability, retained, producer_omitted, emitted) = match sheet.parse()
            {
                Some(parse) => (
                    "reported",
                    Some(parse.diagnostics.len()),
                    Some(parse.diagnostics_omitted()),
                    Some(parse.stats.diagnostics_emitted),
                ),
                None if sheet.state() == "not-requested"
                    || sheet.participation() == "host-inactive" =>
                {
                    ("not-applicable", None, None, None)
                }
                None => ("unavailable", None, None, None),
            };
            let row = format_args!(
                "sheet[{}]: source={} slot-offset={} css-order={} state={} acquisition={} decode={} installation={} receipt={} parse={} participation={} media-deferred={} provenance={} diagnostics={} retained={:?} emitted={:?} producer-omitted={:?}\n",
                sheet.order(),
                source,
                source_offset,
                order.get(),
                sheet.state(),
                acquisition,
                sheet.decoding(),
                installation,
                receipt,
                sheet.completeness(),
                sheet.participation(),
                sheet.media_deferred(),
                provenance,
                diagnostic_availability,
                retained,
                emitted,
                producer_omitted
            );
            if !append_optional(&mut out, OPTIONAL_HEAD_CAP, row)? {
                sheet_admission_closed = true;
                continue;
            }
            sheet_written += 1;
            if let Some(parse) = sheet.parse() {
                for diagnostic in parse.diagnostics.iter().take(16) {
                    if append_optional(
                        &mut out,
                        OPTIONAL_HEAD_CAP,
                        format_args!(
                            "  css-diagnostic={}/{}\n",
                            diagnostic.kind.stable_code(),
                            diagnostic.severity.snapshot_label()
                        ),
                    )? {
                        css_diagnostics_shown += 1;
                    } else {
                        sheet_admission_closed = true;
                        break;
                    }
                }
            }
        }
        append(
            &mut out,
            BYTES,
            format_args!(
                "computed: resolved={} computed={} frame-elements={} dependency={}\n",
                self.resolved.entries().len(),
                self.computed.entries().len(),
                self.element_styles().len(),
                dependency_label(self.dependency_evidence())
            ),
        )?;
        let mut computed_written = 0usize;
        if self.resolved.entries().len() != self.computed.entries().len()
            || self.element_styles().len() != self.computed.entries().len()
        {
            return Err(AssemblyObservationError::Inconsistent(
                AssemblyEvidence::ComputedStyle,
            ));
        }
        for ((entry, resolved), frame_style) in self
            .computed
            .entries()
            .iter()
            .zip(self.resolved.entries())
            .zip(self.element_styles())
            .take(ROWS)
        {
            if entry.selector_element_id() != resolved.selector_element_id()
                || entry.style() != frame_style.style()
            {
                return Err(AssemblyObservationError::Inconsistent(
                    AssemblyEvidence::ComputedStyle,
                ));
            }
            let (r, g, b, a) = entry.style().color();
            let (br, bg, bb, ba) = entry.style().background_color();
            let color_source =
                resolved_source_label(resolved.style(), css::CascadePropertyId::Color)?;
            let background_source =
                resolved_source_label(resolved.style(), css::CascadePropertyId::BackgroundColor)?;
            let display_source =
                resolved_source_label(resolved.style(), css::CascadePropertyId::Display)?;
            if append_optional(
                &mut out,
                OPTIONAL_HEAD_CAP,
                format_args!(
                    "computed[{}]: element-local=Some({}) color={r},{g},{b},{a} color-source={} background={br},{bg},{bb},{ba} background-source={} display={:?} display-source={}\n",
                    computed_written,
                    computed_written,
                    color_source,
                    background_source,
                    entry.style().display(),
                    display_source,
                ),
            )? {
                computed_written += 1;
            } else {
                break;
            }
        }
        append(
            &mut out,
            BYTES,
            format_args!(
                "render-work: style={:?} layout={:?} paint={:?} orchestration={:?} repaint={:?}\n",
                self.trace.style.kind,
                self.trace.layout.kind,
                self.trace.paint.kind,
                self.trace.frame_orchestration.kind,
                self.trace.repaint_execution.scope
            ),
        )?;
        append(&mut out, BYTES, format_args!("semantic-phase-order:"))?;
        for phase in &self.trace.semantic_phase_order {
            append(&mut out, BYTES, format_args!(" {:?}", phase))?;
        }
        append(
            &mut out,
            BYTES,
            format_args!(
                "\nfinal-render: layout=current paint=current output=accepted discard=false paint-tree=artifact-tree\n"
            ),
        )?;
        let (layout_seen, layout_written, layout_limited) = {
            let mut state = SnapshotTraversal::new(&mut out, BYTES - FOOTER, self.element_styles());
            snapshot_layout(self.layout().root(), 0, &mut state)?;
            (state.seen, state.written, state.limited)
        };
        let (paint_seen, paint_written, paint_limited, backgrounds, backgrounds_limited) = {
            let mut state = SnapshotTraversal::new(&mut out, BYTES - FOOTER, self.element_styles());
            snapshot_paint(self.paint.tree().root(), 0, &mut state)?;
            (
                state.seen,
                state.written,
                state.limited,
                state.backgrounds,
                state.backgrounds_limited,
            )
        };
        let mut output_seen = 0usize;
        let mut output_written = 0usize;
        let mut output_limited = false;
        for (output_inspected, item) in self.output().shapes.iter().enumerate() {
            if output_inspected >= 1024 {
                output_limited = true;
                break;
            }
            if let egui::Shape::Rect(rect) = &item.shape {
                if rect.fill.a() != 255 || rect.fill == egui::Color32::TRANSPARENT {
                    continue;
                }
                finite_geometry(
                    [
                        rect.rect.min.x,
                        rect.rect.min.y,
                        rect.rect.width(),
                        rect.rect.height(),
                    ],
                    AssemblyEvidence::Output,
                )?;
                output_seen = output_seen
                    .checked_add(1)
                    .ok_or(AssemblyObservationError::CounterOverflow)?;
                if output_written >= ROWS {
                    continue;
                }
                let [r, g, b, a] = rect.fill.to_array();
                let mut matching_backgrounds = 0usize;
                for background in backgrounds.iter().flatten() {
                    if background.rect.width == rect.rect.width()
                        && background.rect.height == rect.rect.height()
                        && [
                            background.color.r,
                            background.color.g,
                            background.color.b,
                            background.color.a,
                        ] == [r, g, b, a]
                    {
                        matching_backgrounds = matching_backgrounds
                            .checked_add(1)
                            .ok_or(AssemblyObservationError::CounterOverflow)?;
                    }
                }
                let correlation_limited = backgrounds_limited || paint_limited;
                let correlation = match matching_backgrounds {
                    0 if correlation_limited => "unavailable-bounded-paint",
                    0 => "unattributed-egui",
                    1 if correlation_limited => "paint-size-color-candidate-lower-bound",
                    1 => "paint-size-color-candidate",
                    _ if correlation_limited => "ambiguous-paint-candidates-lower-bound",
                    _ => "ambiguous-paint-candidates",
                };
                if append_optional(
                    &mut out,
                    BYTES - FOOTER,
                    format_args!(
                        "output-fill[{}]: correlation={} rect={:?},{:?},{:?},{:?} color={r},{g},{b},{a}\n",
                        output_written,
                        correlation,
                        rect.rect.min.x,
                        rect.rect.min.y,
                        rect.rect.width(),
                        rect.rect.height()
                    ),
                )? {
                    output_written += 1;
                } else {
                    output_limited = true;
                    break;
                }
            }
        }
        append(
            &mut out,
            BYTES,
            format_args!(
                "omitted: sheets={} css-diagnostics={} css-producer-omitted-sheets={} computed={} layout={} paint={} output-fills={} layout-lower-bound={} paint-lower-bound={} paint-background-correlation-lower-bound={} output-lower-bound={}\n",
                sheet_total - sheet_written,
                css_diagnostics - css_diagnostics_shown,
                css_producer_omitted_sheets,
                self.computed.entries().len() - computed_written,
                layout_seen - layout_written,
                paint_seen - paint_written,
                output_seen - output_written,
                layout_limited,
                paint_limited,
                backgrounds_limited || paint_limited,
                output_limited
            ),
        )?;
        Ok(out)
    }
}

fn dependency_label(value: crate::page::StyleDependencyEvidence<'_>) -> &'static str {
    match value {
        crate::page::StyleDependencyEvidence::Current(artifact) => match artifact.availability() {
            css::StyleDependencyAvailability::Complete => "current-complete",
            css::StyleDependencyAvailability::ConservativeUnavailable => {
                "current-conservative-unavailable"
            }
        },
        crate::page::StyleDependencyEvidence::Missing => "missing",
        crate::page::StyleDependencyEvidence::IncompatibleKey => "incompatible-key",
        crate::page::StyleDependencyEvidence::IncompatibleEnvironment => "incompatible-environment",
    }
}

fn resolved_source_label(
    style: &css::ResolvedStyle,
    property: css::CascadePropertyId,
) -> Result<&'static str, AssemblyObservationError> {
    let entry = style
        .get(property)
        .ok_or(AssemblyObservationError::Inconsistent(
            AssemblyEvidence::ComputedStyle,
        ))?;
    Ok(match entry.source() {
        css::ResolvedValueSource::Winner(winner) => match winner.source {
            css::CascadeDeclarationSource::InlineStyle(_) => match winner.priority.band() {
                css::CascadeOriginBand::AuthorImportant => "style-attribute-important",
                _ => "style-attribute",
            },
            css::CascadeDeclarationSource::Stylesheet(_) => match winner.priority.band() {
                css::CascadeOriginBand::UserAgentNormal => "ua-stylesheet",
                css::CascadeOriginBand::AuthorNormal => "author-stylesheet",
                css::CascadeOriginBand::AuthorImportant => "author-important-stylesheet",
                _ => "other-stylesheet",
            },
        },
        css::ResolvedValueSource::ImageDimensionHint(_) => "image-hint",
        css::ResolvedValueSource::Inherited => "inherited",
        css::ResolvedValueSource::Initial(_) => "initial",
        css::ResolvedValueSource::CssWideKeyword(css::CssWideResolvedSource::Initial {
            ..
        }) => "css-wide-initial",
        css::ResolvedValueSource::CssWideKeyword(css::CssWideResolvedSource::Inherited {
            ..
        }) => "css-wide-inherited",
    })
}

fn sampled_element_index(styles: &[FrameElementStyle], node_id: Id) -> Option<usize> {
    styles
        .iter()
        .take(16)
        .position(|style| style.node_id() == node_id)
}

pub(super) fn finite_geometry(
    values: [f32; 4],
    evidence: AssemblyEvidence,
) -> Result<(), AssemblyObservationError> {
    if values.into_iter().all(f32::is_finite) {
        Ok(())
    } else {
        Err(AssemblyObservationError::Inconsistent(evidence))
    }
}

struct SnapshotRow {
    bytes: [u8; 1024],
    len: usize,
}
impl SnapshotRow {
    fn new() -> Self {
        Self {
            bytes: [0; 1024],
            len: 0,
        }
    }
}
impl Write for SnapshotRow {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        let end = self.len.checked_add(value.len()).ok_or(fmt::Error)?;
        if end > self.bytes.len() {
            return Err(fmt::Error);
        }
        self.bytes[self.len..end].copy_from_slice(value.as_bytes());
        self.len = end;
        Ok(())
    }
}
pub(super) fn append_optional(
    out: &mut String,
    cap: usize,
    args: fmt::Arguments<'_>,
) -> Result<bool, AssemblyObservationError> {
    let mut row = SnapshotRow::new();
    fmt::write(&mut row, args).map_err(|_| AssemblyObservationError::OutputLimit)?;
    if out
        .len()
        .checked_add(row.len)
        .ok_or(AssemblyObservationError::CounterOverflow)?
        > cap
    {
        return Ok(false);
    }
    out.push_str(
        std::str::from_utf8(&row.bytes[..row.len])
            .map_err(|_| AssemblyObservationError::OutputLimit)?,
    );
    Ok(true)
}
pub(super) fn append(
    out: &mut String,
    cap: usize,
    args: fmt::Arguments<'_>,
) -> Result<(), AssemblyObservationError> {
    if append_optional(out, cap, args)? {
        Ok(())
    } else {
        Err(AssemblyObservationError::OutputLimit)
    }
}
pub(super) fn reserve_snapshot(capacity: usize) -> Result<String, AssemblyObservationError> {
    let mut out = String::new();
    out.try_reserve_exact(capacity)
        .map_err(|_| AssemblyObservationError::OutputAllocation)?;
    Ok(out)
}
struct SnapshotTraversal<'a> {
    seen: usize,
    work: usize,
    written: usize,
    limited: bool,
    out: &'a mut String,
    cap: usize,
    styles: &'a [FrameElementStyle],
    backgrounds: [Option<gfx::paint::PaintBackground>; 16],
    background_count: usize,
    backgrounds_limited: bool,
}
impl<'a> SnapshotTraversal<'a> {
    fn new(out: &'a mut String, cap: usize, styles: &'a [FrameElementStyle]) -> Self {
        Self {
            seen: 0,
            work: 0,
            written: 0,
            limited: false,
            out,
            cap,
            styles,
            backgrounds: [None; 16],
            background_count: 0,
            backgrounds_limited: false,
        }
    }
}
fn snapshot_layout(
    node: layout::RetainedBoxView<'_>,
    depth: usize,
    state: &mut SnapshotTraversal<'_>,
) -> Result<(), AssemblyObservationError> {
    if state.work >= 1024 || depth >= 64 {
        state.limited = true;
        return Ok(());
    }
    state.work = state
        .work
        .checked_add(1)
        .ok_or(AssemblyObservationError::CounterOverflow)?;
    let Some(rect) = node.border_box() else {
        return Ok(());
    };
    finite_geometry(
        [rect.x, rect.y, rect.width, rect.height],
        AssemblyEvidence::Layout,
    )?;
    if node.direct_node_id().is_some() {
        state.seen = state
            .seen
            .checked_add(1)
            .ok_or(AssemblyObservationError::CounterOverflow)?;
        if state.written < 16 {
            if append_optional(
                state.out,
                state.cap,
                format_args!(
                    "layout[{}]: element-local={:?} rect={:?},{:?},{:?},{:?}\n",
                    state.written,
                    node.direct_node_id()
                        .and_then(|id| sampled_element_index(state.styles, id)),
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height
                ),
            )? {
                state.written += 1;
            } else {
                state.limited = true;
                return Ok(());
            }
        }
    }
    for child in node.children() {
        if state.limited {
            break;
        }
        snapshot_layout(child, depth + 1, state)?;
    }
    Ok(())
}
fn snapshot_paint(
    node: &gfx::paint::PaintNode,
    depth: usize,
    state: &mut SnapshotTraversal<'_>,
) -> Result<(), AssemblyObservationError> {
    if state.work >= 1024 || depth >= 64 {
        state.limited = true;
        return Ok(());
    }
    state.work = state
        .work
        .checked_add(1)
        .ok_or(AssemblyObservationError::CounterOverflow)?;
    snapshot_paint_primitives(node.primitives(), state)?;
    if !state.limited {
        for child in node.children() {
            if state.limited {
                break;
            }
            snapshot_paint(child, depth + 1, state)?;
        }
    }
    if !state.limited {
        snapshot_paint_primitives(node.post_primitives(), state)?;
    }
    Ok(())
}
fn snapshot_paint_primitives(
    primitives: &[gfx::paint::PaintPrimitive],
    state: &mut SnapshotTraversal<'_>,
) -> Result<(), AssemblyObservationError> {
    for primitive in primitives {
        if state.work >= 1024 {
            state.limited = true;
            break;
        }
        state.work = state
            .work
            .checked_add(1)
            .ok_or(AssemblyObservationError::CounterOverflow)?;
        state.seen = state
            .seen
            .checked_add(1)
            .ok_or(AssemblyObservationError::CounterOverflow)?;
        if let gfx::paint::PaintPrimitive::Background(bg) = primitive {
            let rect = bg.rect;
            finite_geometry(
                [rect.x, rect.y, rect.width, rect.height],
                AssemblyEvidence::Paint,
            )?;
            if state.background_count < state.backgrounds.len() {
                state.backgrounds[state.background_count] = Some(*bg);
                state.background_count += 1;
            } else {
                state.backgrounds_limited = true;
            }
        }
        if state.written >= 16 {
            continue;
        }
        if let gfx::paint::PaintPrimitive::Background(bg) = primitive {
            let rect = bg.rect;
            if append_optional(
                state.out,
                state.cap,
                format_args!(
                    "paint[{}]: background element-local={:?} anonymous={} rect={:?},{:?},{:?},{:?} color={},{},{},{}\n",
                    state.written,
                    sampled_element_index(state.styles, bg.source.node_id),
                    bg.source.anonymous,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    bg.color.r,
                    bg.color.g,
                    bg.color.b,
                    bg.color.a
                ),
            )? {
                state.written += 1;
            } else {
                state.limited = true;
                break;
            }
        } else if append_optional(
            state.out,
            state.cap,
            format_args!(
                "paint[{}]: kind={:?} element-local={:?} anonymous={:?}\n",
                state.written,
                primitive.kind(),
                primitive_source(primitive)
                    .and_then(|source| sampled_element_index(state.styles, source.node_id)),
                primitive_source(primitive).map(|source| source.anonymous)
            ),
        )? {
            state.written += 1;
        } else {
            state.limited = true;
            break;
        }
    }
    Ok(())
}

fn primitive_source(primitive: &gfx::paint::PaintPrimitive) -> Option<gfx::paint::PaintSource> {
    use gfx::paint::PaintPrimitive;
    match primitive {
        PaintPrimitive::Background(value) => Some(value.source),
        PaintPrimitive::Border(value) => Some(value.source),
        PaintPrimitive::Outline(value) => Some(value.source),
        PaintPrimitive::ListMarker(value) => Some(value.source),
        PaintPrimitive::Clip(value) => Some(value.source),
        PaintPrimitive::ColumnRule(value) => Some(value.source),
        PaintPrimitive::Text(value) => Some(value.source),
        PaintPrimitive::TextDecoration(value) => Some(value.source),
        PaintPrimitive::InlineBox(value) => value.source,
        PaintPrimitive::Replaced(value) => value.source,
    }
}

impl Tab {
    pub fn render_observed_frame<'tab>(
        &'tab mut self,
        ctx: &egui::Context,
        input: egui::RawInput,
    ) -> Result<CompletedPageFrame<'tab>, FrameObservationError> {
        match self.static_input_settlement() {
            Ok(super::load_observation::StaticInputSettlement::SettledInputsOnly) => {}
            Ok(_) => return Err(FrameObservationError::IncompleteDocument),
            Err(_) => return Err(FrameObservationError::InvalidArtifacts),
        }
        if self.document_load.parse_status != DocumentParseStatus::Complete
            || self.dom_handle.is_none()
            || self.page.dom.is_none()
            || self.page.document_mode.is_none()
            || self.loading
        {
            return Err(FrameObservationError::IncompleteDocument);
        }
        if self.active_document_request_id().is_none() {
            return Err(FrameObservationError::IncompleteDocument);
        }
        let stamp = (
            self.active_document_request_id(),
            self.dom_handle,
            self.dom_version,
            self.page.document_mode,
        );
        let mut draft = None;
        ctx.begin_pass(input);
        let status = self.ui_content_inner(ctx, Some(&mut draft));
        let output = ctx.end_pass();
        let status = status.map_err(FrameObservationError::Style)?;
        if stamp
            != (
                self.active_document_request_id(),
                self.dom_handle,
                self.dom_version,
                self.page.document_mode,
            )
            || self.document_load.parse_status != DocumentParseStatus::Complete
        {
            return Err(FrameObservationError::DocumentChanged);
        }
        match self.static_input_settlement() {
            Ok(super::load_observation::StaticInputSettlement::SettledInputsOnly) => {}
            Ok(_) => return Err(FrameObservationError::IncompleteDocument),
            Err(_) => return Err(FrameObservationError::InvalidArtifacts),
        }
        validate_frame_output(status, !self.pending_render_work.is_empty(), &output)?;
        let draft = draft.ok_or(FrameObservationError::InvalidArtifacts)?;
        if !draft.layout_viewport_width.is_finite() || !self.page.accepts_observed_artifacts(&draft)
        {
            return Err(FrameObservationError::InvalidArtifacts);
        }
        Ok(CompletedPageFrame {
            tab: self,
            draft,
            output,
        })
    }
}

// Shared by the entry and focused failure regressions. No draft can be published
// when the production frame requests another execution or egui discards it.
pub(super) fn validate_frame_output(
    status: PageFrameStatus,
    pending_work: bool,
    output: &egui::FullOutput,
) -> Result<(), FrameObservationError> {
    if status != PageFrameStatus::Rendered || pending_work {
        return Err(FrameObservationError::FrameNotAccepted);
    }
    if output.platform_output.requested_discard() {
        return Err(FrameObservationError::Discarded);
    }
    Ok(())
}
