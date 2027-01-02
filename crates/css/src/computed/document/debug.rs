//! Stable debug snapshot formatting for computed document styles.

use std::fmt::Write;

use super::model::ComputedDocumentStyle;

impl ComputedDocumentStyle {
    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 1").expect("write snapshot");
        writeln!(&mut out, "computed-document-style").expect("write snapshot");
        for (index, entry) in self.entries.iter().enumerate() {
            writeln!(
                &mut out,
                "element[{index}]: selector-id={} namespace={} name=\"{}\"",
                entry.selector_element_id.get(),
                entry.element_namespace.snapshot_name(),
                entry.element_name
            )
            .expect("write snapshot");
            for line in entry.style.to_debug_snapshot().lines().skip(2) {
                let line = line.strip_prefix("  ").unwrap_or(line);
                writeln!(&mut out, "  {line}").expect("write snapshot");
            }
        }
        out
    }
}

use super::super::{style::ComputedStyle, value::ComputedValue};
use crate::{
    PropertyId,
    cascade::ResolvedStyle,
    selectors::SelectorDomElementId,
    values::{CssLengthUnit, ViewportBasis, ViewportBinding},
};

const MAX_ROWS: usize = 128;
const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
enum Origin {
    Direct {
        coefficient: f64,
        unit: CssLengthUnit,
        axis: f32,
        bounded: bool,
    },
    Inherited(SelectorDomElementId),
    ElementFontSize,
}

#[derive(Clone, Copy, Debug)]
struct Observation {
    element: SelectorDomElementId,
    property: PropertyId,
    origin: Origin,
    pixels: Option<f32>,
}

// Only a truncated document needs a counter. Keep it after the visible
// rows so an empty document needs neither storage nor a separate count.
#[derive(Clone, Copy, Debug)]
enum Record {
    Row(Observation),
    Omitted(usize),
}

#[derive(Debug)]
pub(super) struct ViewportObservations(Result<Vec<Record>, std::fmt::Error>);

impl Default for ViewportObservations {
    fn default() -> Self {
        Self(Ok(Vec::new()))
    }
}

impl Clone for ViewportObservations {
    fn clone(&self) -> Self {
        // Retained style comparison copies the document. Diagnostic allocation
        // failure must remain local to the copy, just as it does during capture.
        self.copy_with_reservation(Vec::try_reserve_exact)
    }
}

impl ViewportObservations {
    fn copy_with_reservation(
        &self,
        reserve: impl FnOnce(&mut Vec<Record>, usize) -> Result<(), std::collections::TryReserveError>,
    ) -> Self {
        let Ok(records) = &self.0 else {
            return Self(Err(std::fmt::Error));
        };
        let mut copy = Vec::new();
        if !records.is_empty() && reserve(&mut copy, records.len()).is_err() {
            return Self(Err(std::fmt::Error));
        }
        // Each push fits the fallibly reserved capacity. Records contain
        // only scalar data, so copying a row cannot allocate either.
        for &record in records {
            copy.push(record);
        }
        Self(Ok(copy))
    }

    pub(super) fn observe(
        &mut self,
        element: SelectorDomElementId,
        parent: Option<SelectorDomElementId>,
        resolved: &ResolvedStyle,
        style: &ComputedStyle,
        basis: ViewportBasis,
    ) {
        if style.viewport_mask == 0 {
            return;
        }
        let count = style.viewport_mask.count_ones() as usize;
        let rows = resolved
            .entries()
            .iter()
            .filter(|entry| style.depends_on_viewport(entry.property()))
            .map(|entry| {
                let property = entry.property();
                let origin = if let Some(length) = entry
                    .winner()
                    .and_then(|winner| winner.value.viewport_length())
                {
                    let unit = length.unit();
                    let axis = basis.axis(unit).ok_or(std::fmt::Error)?;
                    let coefficient = length.numeric_value();
                    let bounded = (coefficient * (f64::from(axis) / 100.0)).abs()
                        > super::super::normalize::viewport_limit(property);
                    Origin::Direct {
                        coefficient,
                        unit,
                        axis,
                        bounded,
                    }
                } else if entry
                    .winner()
                    .and_then(|winner| winner.value.parsed())
                    .is_some_and(|value| value.value().uses_element_font_size())
                {
                    Origin::ElementFontSize
                } else {
                    Origin::Inherited(parent.ok_or(std::fmt::Error)?)
                };
                use crate::{Length::Px, LengthPercentage::Length};
                let pixels = match style.get(property).value() {
                    ComputedValue::Length(Px(px))
                    | ComputedValue::LineHeight(crate::values::LineHeight::Length(Px(px)))
                    | ComputedValue::LengthPercentageOrAuto(Some(Length(Px(px))))
                    | ComputedValue::LengthPercentageOrNone(Some(Length(Px(px)))) => Some(px),
                    // Composite values can contain several lengths and percentages.
                    // The origin reports the first viewport length, and the style
                    // snapshot carries the complete computed value.
                    ComputedValue::AdvancedLayout(_) | ComputedValue::Visual(_) => None,
                    _ => return Err(std::fmt::Error),
                };
                Ok(Observation {
                    element,
                    property,
                    origin,
                    pixels,
                })
            });
        self.capture(count, rows);
    }

    fn capture(
        &mut self,
        count: usize,
        mut rows: impl Iterator<Item = Result<Observation, std::fmt::Error>>,
    ) {
        let Ok(records) = &mut self.0 else { return };
        if let Some(Record::Omitted(omitted)) = records.last_mut() {
            *omitted = omitted.saturating_add(count);
            return;
        }
        let visible = count.min(MAX_ROWS - records.len());
        for _ in 0..visible {
            let Some(Ok(row)) = rows.next() else {
                self.0 = Err(std::fmt::Error);
                return;
            };
            if records.try_reserve(1).is_err() {
                self.0 = Err(std::fmt::Error);
                return;
            }
            records.push(Record::Row(row));
        }
        if count > visible {
            if records.try_reserve_exact(1).is_err() {
                self.0 = Err(std::fmt::Error);
                return;
            }
            records.push(Record::Omitted(count - visible));
        }
    }
}

struct Snapshot(String);
impl std::fmt::Write for Snapshot {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        if text.len() > MAX_BYTES - self.0.len() {
            return Err(std::fmt::Error);
        }
        self.0
            .try_reserve(text.len())
            .map_err(|_| std::fmt::Error)?;
        self.0.push_str(text);
        Ok(())
    }
}

impl ComputedDocumentStyle {
    /// Bounded internal observation. Rejected declarations are detailed by AF5.
    #[doc(hidden)]
    pub fn viewport_debug_snapshot(&self) -> Result<String, std::fmt::Error> {
        let records = self
            .observations
            .0
            .as_deref()
            .map_err(|_| std::fmt::Error)?;
        let (rows, omitted) = match records.split_last() {
            Some((Record::Omitted(count), rows)) => (rows, *count),
            _ => (records, 0),
        };
        let mut out = Snapshot(String::new());
        let availability = match self.viewport {
            ViewportBinding::Eligibility(Some(reason)) => reason.label(),
            ViewportBinding::Independent => match self.media {
                crate::media::MediaCompatibility::Dependent(facts) => ViewportBasis::from(facts)
                    .unavailable()
                    .map_or("screen", |reason| reason.label()),
                _ => "independent",
            },
            _ => "screen",
        };
        writeln!(
            out,
            "version: 1\nviewport-resolution\nbasis: {availability}\ncount: {} truncated: {}",
            rows.len().saturating_add(omitted),
            omitted > 0
        )?;
        for record in rows {
            let Record::Row(row) = record else {
                return Err(std::fmt::Error);
            };
            write!(
                out,
                "selector-id={} property={} ",
                row.element.get(),
                row.property.name()
            )?;
            match &row.origin {
                Origin::Direct {
                    coefficient,
                    unit,
                    axis,
                    bounded,
                } => write!(
                    out,
                    "value={coefficient:?}{} basis={axis}px bounded={bounded} ",
                    unit.suffix()
                )?,
                Origin::ElementFontSize => write!(out, "source=element-font-size ")?,
                Origin::Inherited(parent) => write!(out, "inherited-from={} ", parent.get())?,
            }
            if let Some(pixels) = row.pixels {
                write!(out, "result={pixels}px ")?;
            }
            writeln!(
                out,
                "dependent=true impact={}",
                super::super::impact::property_invalidation_impact(row.property).as_debug_label()
            )?;
        }
        Ok(out.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_capture_failure_is_sticky_and_isolated_from_style() {
        let mut document = ComputedDocumentStyle::new(
            crate::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks),
            crate::media::MediaCompatibility::Independent,
            ViewportBinding::Independent,
            ViewportObservations::default(),
            Vec::new(),
        );
        assert_eq!(document.observations.0.as_ref().unwrap().capacity(), 0);
        assert_eq!(document.clone().observations.0.unwrap().capacity(), 0);
        let empty = document
            .observations
            .copy_with_reservation(|_, _| panic!("empty copy reserved storage"));
        assert_eq!(empty.0.unwrap().capacity(), 0);
        let ordinary = document.to_debug_snapshot();
        document
            .observations
            .capture(1, std::iter::once(Err(std::fmt::Error)));
        assert!(document.viewport_debug_snapshot().is_err());
        document.observations.capture(0, std::iter::empty());
        assert!(document.viewport_debug_snapshot().is_err());
        assert!(document.clone().viewport_debug_snapshot().is_err());
        assert_eq!(document.to_debug_snapshot(), ordinary);
    }

    #[test]
    fn viewport_copy_reservation_failure_preserves_retained_style_and_impact() {
        use crate::ComputedDocumentStyleInvalidationImpact::{LayoutAffecting, NoVisualImpact};
        use html::internal::{Id, html_name, node_element_from_parts, unqualified_attribute};

        let dom = html::Node::Document {
            id: Id(1),
            doctype: None,
            children: vec![node_element_from_parts(
                Id(2),
                html_name("div"),
                vec![unqualified_attribute("style", "width:10vw")],
                vec![],
                vec![],
            )],
        };
        let compute = |width| {
            let limits = crate::StyleResolutionLimits::default();
            let facts = crate::MediaEnvironment::new(
                crate::MediaTarget::Screen,
                Some((width, 600.)),
                None,
                None,
            );
            let collection =
                crate::RuleCollection::try_new_with_media(&[], &limits, facts).unwrap();
            let resolved = crate::try_resolve_document_styles_from_rule_collection_with_limits(
                &dom,
                crate::SelectorMatchingEnvironment::new(html::DocumentMode::NoQuirks),
                &collection,
                &limits,
            )
            .unwrap();
            crate::compute_document_styles_from_resolved_styles(&dom, &resolved).unwrap()
        };
        let original = compute(800.);
        let snapshot = original.viewport_debug_snapshot().unwrap();
        assert!(snapshot.contains("result=80px"));
        let mut previous = original.clone();
        assert_eq!(previous, original);
        assert_eq!(previous.viewport_debug_snapshot().unwrap(), snapshot);
        // Capacity overflow rejects the reservation before touching the allocator.
        previous.observations = original.observations.copy_with_reservation(|records, len| {
            assert_eq!(len, 1);
            records.try_reserve_exact(usize::MAX)
        });
        assert_eq!(previous, original);
        assert!(previous.viewport_debug_snapshot().is_err());
        let retained = previous.clone();
        assert_eq!(retained, previous);
        assert_eq!(retained, original);
        assert!(retained.viewport_debug_snapshot().is_err());
        assert_eq!(original.viewport_debug_snapshot().unwrap(), snapshot);
        assert_eq!(previous.entries(), original.entries());
        assert_eq!(previous.to_debug_snapshot(), original.to_debug_snapshot());
        assert_eq!(
            original.invalidation_impact_against(&previous),
            NoVisualImpact
        );
        assert_eq!(
            compute(400.).invalidation_impact_against(&previous),
            LayoutAffecting
        );
    }

    #[test]
    fn viewport_writer_rejects_overflow_without_partial_utf8() {
        let mut snapshot = Snapshot(String::new());
        snapshot.write_str(&"x".repeat(MAX_BYTES - 1)).unwrap();
        assert!(snapshot.write_str("é").is_err());
        snapshot.write_str("x").unwrap();
        assert!(snapshot.write_str("x").is_err());
        assert_eq!(snapshot.0.len(), MAX_BYTES);
    }
}
