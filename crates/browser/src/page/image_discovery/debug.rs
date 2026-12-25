//! Redacted formatting of the exact inventory. No secondary discovery pass.

use super::selection::{
    CandidateFacts, DeclarationEvidence, DeferredSizes, DescriptorFact, EntryEvidence, EntrySyntax,
    ImageSelectionBatch, ImageSelectionError, ImageSelectionOutcome, SelectedAddress,
    SourceOutcome,
};
use super::{
    Authored, CandidateOutcome, DeferredAttribute, ImageAddress, ImageDescriptor, ImageDiscovery,
    ImageDiscoveryError, ImageOccurrence, ImgSrc, Limit, ResponsiveAttributes, SrcsetEntry,
};
use std::fmt::{self, Write};

const OUTPUT_BYTES: usize = 16 * 1024;
const FOOTER_BYTES: usize = 1024;
const ROW_BYTES: usize = 1024;
const ROWS: usize = 64;
const DIAGNOSTICS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageDiscoverySnapshotError {
    OutputAllocation,
    OutputLimit,
}

#[cfg(test)]
pub(crate) fn image_discovery_snapshot(
    inventory: Result<Option<ImageDiscovery<'_>>, ImageDiscoveryError>,
) -> Result<String, ImageDiscoverySnapshotError> {
    ImageDiscoverySnapshot::new()?.finish(&inventory)
}

#[derive(Clone, Copy)]
struct FormatLimits {
    bytes: usize,
    row_bytes: usize,
    rows: usize,
    diagnostics: usize,
}

impl Default for FormatLimits {
    fn default() -> Self {
        Self {
            bytes: OUTPUT_BYTES,
            row_bytes: ROW_BYTES,
            rows: ROWS,
            diagnostics: DIAGNOSTICS,
        }
    }
}

struct Row {
    bytes: [u8; ROW_BYTES],
    len: usize,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            bytes: [0; ROW_BYTES],
            len: 0,
        }
    }
}

impl Row {
    fn text(&self) -> Result<&str, ImageDiscoverySnapshotError> {
        std::str::from_utf8(&self.bytes[..self.len])
            .map_err(|_| ImageDiscoverySnapshotError::OutputLimit)
    }
}

impl Write for Row {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        let end = self.len.checked_add(value.len()).ok_or(fmt::Error)?;
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(value.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum StructuralOmission {
    RowCount,
    Bytes,
    RowScratch,
}

pub(crate) struct ImageDiscoverySnapshot {
    text: String,
    limits: FormatLimits,
    structural_omission: Option<StructuralOmission>,
    rows: usize,
    diagnostics: usize,
    diagnostic_omission: bool,
}

impl ImageDiscoverySnapshot {
    pub(crate) fn new() -> Result<Self, ImageDiscoverySnapshotError> {
        Self::with_limits(FormatLimits::default())
    }

    fn with_limits(limits: FormatLimits) -> Result<Self, ImageDiscoverySnapshotError> {
        let mut text = String::new();
        text.try_reserve_exact(limits.bytes)
            .map_err(|_| ImageDiscoverySnapshotError::OutputAllocation)?;
        Ok(Self {
            text,
            limits,
            structural_omission: None,
            rows: 0,
            diagnostics: 0,
            diagnostic_omission: false,
        })
    }

    fn write(&mut self, args: fmt::Arguments<'_>) -> bool {
        let mut row = Row::default();
        if row.write_fmt(args).is_err() || row.len > self.limits.row_bytes {
            self.structural_omission = Some(StructuralOmission::RowScratch);
            return false;
        }
        let available = self
            .limits
            .bytes
            .saturating_sub(FOOTER_BYTES)
            .saturating_sub(self.text.len());
        if row.len > available {
            self.structural_omission = Some(StructuralOmission::Bytes);
            return false;
        }
        if let Ok(text) = row.text() {
            self.text.push_str(text);
            true
        } else {
            self.structural_omission = Some(StructuralOmission::RowScratch);
            false
        }
    }

    pub(crate) fn structure(&mut self, args: fmt::Arguments<'_>) -> bool {
        if self.rows == self.limits.rows {
            self.structural_omission = Some(StructuralOmission::RowCount);
            return false;
        }
        if !self.write(args) {
            return false;
        }
        self.rows += 1;
        true
    }

    fn diagnostic(&mut self, args: fmt::Arguments<'_>) -> bool {
        if self.diagnostics == self.limits.diagnostics {
            self.diagnostic_omission = true;
            return true;
        }
        if !self.write(args) {
            return false;
        }
        self.diagnostics += 1;
        true
    }

    fn address_diagnostics(&mut self, label: fmt::Arguments<'_>, address: &ImageAddress) -> bool {
        for diagnostic in address.diagnostics() {
            if !self.diagnostic(format_args!("    {label} ah={diagnostic:?}\n")) {
                return false;
            }
        }
        true
    }

    fn occurrences(&mut self, inventory: &ImageDiscovery<'_>) {
        for (index, occurrence) in inventory.occurrences.iter().enumerate() {
            let responsive = occurrence.responsive();
            let metadata = ResponsiveMetadata(responsive);
            let accepted = match occurrence {
                ImageOccurrence::Img(owner) => {
                    let picture = owner.picture.as_ref().map(|p| p.picture_order);
                    let preceders = owner
                        .picture
                        .as_ref()
                        .and_then(|p| inventory.checked_source_indices(p))
                        .map_or(0, <[usize]>::len);
                    let (input, address) = match &owner.fallback {
                        ImgSrc::Missing => ("missing", None),
                        ImgSrc::Empty => ("empty", None),
                        ImgSrc::AsciiWhitespace(source) => {
                            ("ascii-whitespace", Some(&source.address))
                        }
                        ImgSrc::Present(source) => ("present", Some(&source.address)),
                    };
                    self.structure(format_args!(
                        "  img[{index}] picture={picture:?} source-prefix={preceders} src={input}/{} {metadata} alt={}\n",
                        AddressLabel(address), owner.alt.presence(),
                    )) && address.is_none_or(|address| {
                        self.address_diagnostics(format_args!("img[{index}] src"), address)
                    })
                }
                ImageOccurrence::PictureSource(source) => self.structure(format_args!(
                    "  source[{index}] picture={} source-order={} {metadata} media={} type={}\n",
                    source.picture_order,
                    source.source_order,
                    DeferredLabel(&source.media),
                    DeferredLabel(&source.mime_type),
                )),
            };
            if !accepted {
                break;
            }
            if !inventory
                .entries(responsive)
                .iter()
                .all(|entry| self.entry(index, entry))
            {
                break;
            }
        }
    }

    fn entry(&mut self, index: usize, entry: &SrcsetEntry<'_>) -> bool {
        let SrcsetEntry::Candidate {
            ordinal,
            input,
            outcome,
        } = entry
        else {
            return self.diagnostic(format_args!(
                "    occurrence[{index}] srcset=unexpected-separator\n"
            ));
        };
        let label = CandidateLabel(index, *ordinal);
        let accepted = match outcome {
            CandidateOutcome::Parsed {
                descriptor,
                address,
            } => self.structure(format_args!(
                "    {label} descriptor={} address={}\n",
                descriptor_label(descriptor),
                AddressLabel(Some(address)),
            )),
            CandidateOutcome::Malformed(error) => self.structure(format_args!(
                "    {label} malformed={error:?} address=inapplicable\n",
            )),
        };
        if !accepted {
            return false;
        }
        if input.notices.multiple_trailing_commas
            && !self.diagnostic(format_args!(
                "    {label} syntax=multiple-trailing-commas\n"
            ))
        {
            return false;
        }
        for _ in 0..input.notices.future_compat_height_count {
            if !self.diagnostic(format_args!("    {label} syntax=future-compat-height\n")) {
                return false;
            }
        }
        match outcome {
            CandidateOutcome::Parsed { address, .. } => {
                self.address_diagnostics(format_args!("{label}"), address)
            }
            CandidateOutcome::Malformed(error) => {
                self.diagnostic(format_args!("    {label} syntax={error:?}\n"))
            }
        }
    }

    fn footer(&mut self, args: fmt::Arguments<'_>) -> Result<(), ImageDiscoverySnapshotError> {
        let mut row = Row::default();
        row.write_fmt(args)
            .map_err(|_| ImageDiscoverySnapshotError::OutputLimit)?;
        if row.len > FOOTER_BYTES || row.len > self.limits.bytes.saturating_sub(self.text.len()) {
            return Err(ImageDiscoverySnapshotError::OutputLimit);
        }
        self.text.push_str(row.text()?);
        Ok(())
    }
}

impl ImageDiscoverySnapshot {
    pub(crate) fn unavailable_fetch(
        mut self,
        reason: fmt::Arguments<'_>,
    ) -> Result<String, ImageDiscoverySnapshotError> {
        self.footer(format_args!("availability=unavailable failure={reason}\n"))?;
        Ok(self.text)
    }

    pub(crate) fn finish_fetch(
        mut self,
        total: usize,
    ) -> Result<String, ImageDiscoverySnapshotError> {
        let omitted = total.saturating_sub(self.rows);
        let reason = self.structural_omission;
        self.footer(format_args!(
            "owners={total} omitted={omitted} reason={reason:?}\n"
        ))?;
        Ok(self.text)
    }

    pub(crate) fn finish_selection(
        mut self,
        selection: &Result<Option<ImageSelectionBatch<'_>>, ImageSelectionError>,
    ) -> Result<String, ImageDiscoverySnapshotError> {
        let header = self.write(format_args!("ImageSelection v1 {{\n"));
        match selection {
            Ok(Some(batch)) => {
                if header {
                    self.selection_rows(batch);
                }
                let (expected_rows, total_diagnostics) = batch.projection_totals();
                let complete = header && self.rows == expected_rows
                    && self.diagnostics == total_diagnostics && self.structural_omission.is_none();
                let Self { rows, diagnostics, structural_omission, .. } = self;
                let counts = &batch.counts;
                let base = if batch.document().addresses().selected_key().is_some() { "frozen" } else { "fallback" };
                let owners = batch.selections().len();
                let jobs = batch.jobs().len();
                self.footer(format_args!(
                    "  availability=committed semantic-complete=true formatting-complete={complete}\n  base={base} owners={owners} unissued-jobs={jobs} sources-evaluated={} entries-inspected={} fallback-inspections={} ranks={} rank-visits={}\n  rows={rows}/{expected_rows} diagnostics={diagnostics}/{total_diagnostics} structural-omission={structural_omission:?} diagnostic-omission={}\n}}\n",
                    counts.source_evaluations, counts.entry_visits, counts.fallback_inspections, counts.ranked, counts.rank_visits, diagnostics != total_diagnostics,
                ))?;
            }
            Ok(None) => self.footer(format_args!(
                "  availability=no-committed-document semantic-complete=not-applicable formatting-complete={header}\n  rows=not-applicable diagnostics=not-applicable\n}}\n",
            ))?,
            Err(error) => self.footer(format_args!(
                "  availability=failed semantic-complete=false formatting-complete={header} error={error:?}\n  rows=unavailable diagnostics=unavailable\n}}\n",
            ))?,
        }
        Ok(self.text)
    }

    fn selection_rows(&mut self, batch: &ImageSelectionBatch<'_>) {
        let mut selections = batch.selections();
        for declaration in batch.declarations() {
            let index = declaration.occurrence();
            let metadata = SelectionMetadata(&declaration);
            let accepted = if let Some((picture, order)) = batch.source_position(index) {
                let decision = batch.source_decision(index).expect("source row");
                let outcome = match decision.outcome {
                    SourceOutcome::Unconsidered => "unconsidered-after-earlier-source",
                    SourceOutcome::NoSupportedCandidate => "no-supported-candidate",
                    SourceOutcome::MediaDeferred => "media-deferred",
                    SourceOutcome::MediaIneligible => "media-ineligible",
                    SourceOutcome::PendingEnvironment => "pending-environment",
                    SourceOutcome::InheritSizes => "owner-sizes",
                    SourceOutcome::MimeIneligible => "mime-ineligible",
                    SourceOutcome::Eligible(_) => "eligible",
                };
                let size = batch.source_size(index);
                self.structure(format_args!(
                    "  source[{index}] picture={picture} source-order={order} {metadata} outcome={outcome} media={:?} type={:?}{}{}\n",
                    decision.media, decision.mime, SizeLabel(size),
                    MediaDiagnosticsLabel(decision.media_diagnostics),
                ))
            } else {
                let selection = selections.next().expect("one row per image owner");
                let picture = selection.picture_order();
                let fallback = selection.fallback();
                self.structure(format_args!(
                    "  img[{}] picture={picture:?} source-prefix={} src={:?}/{:?}/{} {metadata} {}{}\n",
                    selection.declaration().occurrence(),
                    selection.preceding_sources().len(),
                    fallback.input,
                    fallback.disposition,
                    SelectionAddressLabel(fallback.address),
                    SelectionLabel(&selection.outcome()),
                    ResponsiveLabel(&selection, batch.environment()),
                )) && fallback.address.is_none_or(|address| {
                    self.selection_address_diagnostics(index, None, address)
                })
            };
            if !accepted
                || !declaration
                    .entries()
                    .all(|entry| self.selection_entry(index, entry))
            {
                break;
            }
        }
    }

    fn selection_entry(&mut self, index: usize, entry: EntryEvidence<'_>) -> bool {
        let EntryEvidence {
            position,
            disposition,
            syntax,
        } = entry;
        let EntrySyntax::Candidate {
            ordinal,
            notices,
            outcome,
        } = syntax
        else {
            return self.structure(format_args!(
                "    occurrence[{index}] separator decision={disposition:?} position={position}\n"
            )) && self.diagnostic(format_args!(
                "    occurrence[{index}] syntax=unexpected-separator\n"
            ));
        };
        let label = CandidateLabel(index, ordinal);
        let accepted = match outcome {
            CandidateFacts::Parsed {
                descriptor,
                address,
            } => self.structure(format_args!(
                "    {label} decision={disposition:?} descriptor={} address={}\n",
                match descriptor {
                    DescriptorFact::Omitted => "omitted",
                    DescriptorFact::Density(0.0) => "density-zero",
                    DescriptorFact::Density(1.0) => "density-one",
                    DescriptorFact::Density(_) => "density",
                    DescriptorFact::WidthDeferred => "width",
                },
                SelectionAddressLabel(Some(address)),
            )),
            CandidateFacts::Malformed(error) => self.structure(format_args!(
                "    {label} decision={disposition:?} malformed={error:?}\n",
            )),
        };
        if !accepted {
            return false;
        }
        if notices.multiple_trailing_commas
            && !self.diagnostic(format_args!(
                "    {label} syntax=multiple-trailing-commas\n"
            ))
        {
            return false;
        }
        let height_rows = notices
            .future_compat_height_count
            .min(self.limits.diagnostics - self.diagnostics);
        for _ in 0..height_rows {
            if !self.diagnostic(format_args!("    {label} syntax=future-compat-height\n")) {
                return false;
            }
        }
        match outcome {
            CandidateFacts::Parsed { address, .. } => {
                self.selection_address_diagnostics(index, Some(ordinal), address)
            }
            CandidateFacts::Malformed(error) => {
                self.diagnostic(format_args!("    {label} syntax={error:?}\n"))
            }
        }
    }

    fn selection_address_diagnostics(
        &mut self,
        index: usize,
        ordinal: Option<usize>,
        address: SelectedAddress<'_>,
    ) -> bool {
        address
            .diagnostics()
            .iter()
            .take(self.limits.diagnostics - self.diagnostics)
            .all(|diagnostic| match ordinal {
                Some(ordinal) => self.diagnostic(format_args!(
                    "    {} ah={diagnostic:?}\n",
                    CandidateLabel(index, ordinal)
                )),
                None => self.diagnostic(format_args!("    img[{index}] src ah={diagnostic:?}\n")),
            })
    }

    pub(crate) fn finish(
        mut self,
        inventory: &Result<Option<ImageDiscovery<'_>>, ImageDiscoveryError>,
    ) -> Result<String, ImageDiscoverySnapshotError> {
        let out = &mut self;
        let header = out.write(format_args!("ImageDiscovery {{\n"));
        match inventory {
        Ok(Some(inventory)) => {
            if header {
                out.occurrences(inventory);
            }
            let candidate_rows = inventory.srcset_entries.iter()
                .filter(|entry| matches!(entry, SrcsetEntry::Candidate { .. })).count();
            let structural_total = inventory.occurrences.len() + candidate_rows;
            let syntax_total = inventory.counts[Limit::SyntaxDiagnostics as usize];
            let ah_total = inventory.counts[Limit::AhDiagnostics as usize];
            let diagnostic_total = syntax_total + ah_total;
            let complete = out.rows == structural_total && out.diagnostics == diagnostic_total
                && out.structural_omission.is_none();
            let Self { rows, diagnostics, structural_omission, diagnostic_omission, .. } = *out;
            out.footer(format_args!(
                "  availability=committed semantic-complete=true formatting-complete={complete}\n  rows={rows}/{structural_total} diagnostics={diagnostics}/{diagnostic_total} syntax-total={syntax_total} ah-total={ah_total}\n  structural-omission={structural_omission:?} diagnostic-limit={diagnostic_omission}\n}}\n",
            ))?;
        }
        Ok(None) => out.footer(format_args!(
            "  availability=no-committed-document semantic-complete=not-applicable formatting-complete={header}\n  rows=not-applicable diagnostics=not-applicable\n}}\n",
        ))?,
        Err(error) => out.footer(format_args!(
            "  availability=failed semantic-complete=false formatting-complete={header} error={error:?}\n  rows=unavailable diagnostics=unavailable\n}}\n",
        ))?,
    }
        Ok(self.text)
    }
}

struct SelectionMetadata<'a>(&'a DeclarationEvidence<'a>);

impl fmt::Display for SelectionMetadata<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let responsive = self.0.responsive;
        let sizes = match self.0.sizes() {
            DeferredSizes::Missing => "missing",
            DeferredSizes::Empty => "empty",
            DeferredSizes::Present(_) => "present",
        };
        write!(
            f,
            "srcset={} sizes={sizes} width={} height={}",
            responsive.srcset.presence(),
            responsive.width.presence(),
            responsive.height.presence()
        )
    }
}

struct MediaDiagnosticsLabel(u16);

impl fmt::Display for MediaDiagnosticsLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 != 0 {
            write!(f, " media-diagnostics={}", self.0)?;
        }
        Ok(())
    }
}

struct SizeLabel(Option<css::media::SourceSize>);

impl fmt::Display for SizeLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(size) = self.0 {
            write!(
                f,
                " source-size={:?}/{:?} skipped={}",
                size.basis,
                size.css_px,
                size.skipped.total()
            )?;
            if size.skipped.total() != 0 {
                write!(f, " skipped-reasons={:?}", size.skipped)?;
            }
        }
        Ok(())
    }
}

struct ResponsiveLabel<'a, 'batch>(
    &'a super::selection::ImageSelection<'batch>,
    Option<crate::rendering::environment::RenderingEnvironment>,
);

impl fmt::Display for ResponsiveLabel<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let selection = self.0;
        if !selection.has_responsive_inputs() {
            return Ok(());
        }
        use crate::rendering::environment::RenderingTarget;
        match self.1 {
            Some(environment) => {
                let target = match environment.target {
                    RenderingTarget::Screen => "screen",
                    RenderingTarget::Print { .. } => "print",
                };
                let axes = environment
                    .media_size()
                    .map(|size| (size.width(), size.height()));
                write!(
                    f,
                    " target={target} query-box={axes:?} dpr={:?}",
                    environment.dpr.value()
                )?;
            }
            None => f.write_str(" target=unestablished")?,
        }
        write!(f, "{}", SizeLabel(selection.size_evidence()))?;
        if selection.has_relative_evidence() {
            for source in selection.preceding_sources() {
                if !matches!(
                    source.eligibility.outcome,
                    SourceOutcome::Eligible(_) | SourceOutcome::NoSupportedCandidate
                ) || source.precedence == super::selection::SourcePrecedence::Bypassed
                {
                    continue;
                }
                write!(
                    f,
                    " owner-source[{}]={:?}",
                    source.declaration.occurrence(),
                    source.precedence
                )?;
                for entry in source.declaration.entries() {
                    write!(f, "/{:?}", entry.disposition)?;
                }
            }
        }
        Ok(())
    }
}

struct SelectionAddressLabel<'a>(Option<SelectedAddress<'a>>);

impl fmt::Display for SelectionAddressLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => f.write_str("inapplicable"),
            Some(SelectedAddress::Resolved {
                address, retrieval, ..
            }) => write!(f, "resolved/{:?}/{retrieval:?}", address.kind()),
            Some(SelectedAddress::Failed(failure)) => write!(f, "failed/{:?}", failure.kind),
        }
    }
}

struct SelectionLabel<'a>(&'a ImageSelectionOutcome<'a>);

impl fmt::Display for SelectionLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ImageSelectionOutcome::Selected(selected) = self.0 else {
            return f.write_str(match self.0 {
                ImageSelectionOutcome::PendingEnvironment => "outcome=pending-environment",
                _ => "outcome=no-supported-candidate",
            });
        };
        let density = match selected.density() {
            0.0 => "zero",
            1.0 => "one",
            density if density.is_subnormal() => "subnormal",
            density if density < 1.0 => "below-one",
            _ => "above-one",
        };
        write!(
            f,
            "outcome=selected source={:?}/{} candidate={:?} density={density}",
            selected.source().kind(),
            selected.source().occurrence(),
            selected.source().candidate_ordinal()
        )?;
        match selected.address() {
            SelectedAddress::Resolved {
                address,
                retrieval,
                diagnostics,
            } => write!(
                f,
                " address=resolved/{:?}/{retrieval:?} ah-events={}",
                address.kind(),
                diagnostics.len()
            ),
            SelectedAddress::Failed(failure) => write!(f, " address=failed/{:?}", failure.kind),
        }
    }
}

struct CandidateLabel(usize, usize);

impl fmt::Display for CandidateLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "occurrence[{}] candidate[{}]", self.0, self.1)
    }
}

struct ResponsiveMetadata<'a>(&'a ResponsiveAttributes<'a>);

impl fmt::Display for ResponsiveMetadata<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields = self.0;
        write!(
            f,
            "srcset={} sizes={} width={} height={}",
            fields.srcset.presence(),
            DeferredLabel(&fields.sizes),
            fields.width.presence(),
            fields.height.presence(),
        )
    }
}

struct DeferredLabel<'a>(&'a DeferredAttribute<'a>);

impl fmt::Display for DeferredLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let authored = self.0.authored();
        f.write_str(authored.presence())?;
        if !matches!(authored, Authored::Missing) {
            f.write_str("/deferred")?;
        }
        Ok(())
    }
}

struct AddressLabel<'a>(Option<&'a ImageAddress>);

impl fmt::Display for AddressLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => f.write_str("inapplicable"),
            Some(ImageAddress::Resolved {
                address, retrieval, ..
            }) => {
                write!(f, "resolved/{:?}/{retrieval:?}", address.kind())
            }
            Some(ImageAddress::Failed(failure)) => write!(f, "failed/{:?}", failure.kind),
        }
    }
}

fn descriptor_label(descriptor: &ImageDescriptor<'_>) -> &'static str {
    match descriptor {
        ImageDescriptor::Omitted => "omitted",
        ImageDescriptor::Density(value) if *value == 0.0 => "density-zero",
        ImageDescriptor::Density(value) if *value == 1.0 => "density-one",
        ImageDescriptor::Density(_) => "density",
        ImageDescriptor::WidthDeferred(_width) => "width-deferred",
    }
}

#[cfg(test)]
pub(super) fn with_test_limits(
    inventory: &Result<Option<ImageDiscovery<'_>>, ImageDiscoveryError>,
    bytes: usize,
    row_bytes: usize,
    rows: usize,
    diagnostics: usize,
) -> Result<String, ImageDiscoverySnapshotError> {
    ImageDiscoverySnapshot::with_limits(FormatLimits {
        bytes,
        row_bytes,
        rows,
        diagnostics,
    })?
    .finish(inventory)
}

#[cfg(test)]
pub(super) fn selection_with_test_output_bytes(
    result: &Result<Option<ImageSelectionBatch<'_>>, ImageSelectionError>,
    bytes: usize,
) -> Result<String, ImageDiscoverySnapshotError> {
    ImageDiscoverySnapshot::with_limits(FormatLimits {
        bytes,
        ..Default::default()
    })?
    .finish_selection(result)
}

impl ImageDiscoverySnapshot {
    pub(crate) fn media_notices(
        &mut self,
        evidence: &super::media::Evidence,
        index: usize,
    ) -> bool {
        let row = &evidence.rows[index];
        for (role, reference) in [
            ("poster", row.poster.as_ref()),
            ("src", row.deferred.as_ref().map(|d| &d.reference)),
        ] {
            if let Some(reference) = reference {
                for diagnostic in &evidence.diagnostics[reference.diagnostics.clone()] {
                    if !self.diagnostic(format_args!("  media[{index}] {role} ah={diagnostic:?}\n"))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub(crate) fn finish_media(
        mut self,
        evidence: &super::media::Evidence,
    ) -> Result<String, ImageDiscoverySnapshotError> {
        let total = evidence.rows.len();
        let omitted = total.saturating_sub(self.rows);
        let notices = evidence.diagnostics.len().saturating_sub(self.diagnostics);
        let reason = self.structural_omission;
        self.footer(format_args!(
            "media={total} omitted={omitted} diagnostics-omitted={notices} reason={reason:?} inventory-refusal={:?} deferred-refusal={:?}\n",
            evidence.failure, evidence.deferred_failure
        ))?;
        Ok(self.text)
    }
}

pub(crate) struct MediaLabel<'a>(pub(crate) &'a super::media::Record);
impl fmt::Display for MediaLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let row = self.0;
        write!(f, "{:?} parent={:?}", row.role, row.parent)?;
        if let Some(d) = &row.deferred {
            write!(
                f,
                " deferred-src={:?}/{:?} shadowed={} type={:?} media={:?}",
                d.reference.input, d.reference.outcome, d.shadowed, d.mime, d.media
            )?;
        } else {
            f.write_str(" deferred-src=unavailable")?;
        }
        if let Some(poster) = &row.poster {
            write!(
                f,
                " current-poster={:?}/{:?} attachment={:?}",
                poster.input, poster.outcome, row.attachment
            )?;
        }
        Ok(())
    }
}
