use std::fmt::Write;

use crate::debug::{
    box_id_debug_label, content_box_for_debug, layout_box_source_debug_label,
    rectangle_debug_label, replaced_kind_debug_label,
};
use crate::{LayoutBox, LayoutPhaseOutput, TextMeasurer};

use super::engine::{layout_document_break_trace, layout_document_debug_lines};
use super::{InlineFragment, LineBox, LineEnd};

impl LayoutPhaseOutput<'_, '_> {
    /// Internal evidence for possible and chosen document line breaks.
    pub fn to_inline_breaks_debug_snapshot(&self, measurer: &dyn TextMeasurer) -> String {
        let mut out = String::from("version: 1\nlayout-inline-breaks\n");
        append_breaks_debug(&mut out, self.root(), measurer);
        out
    }
}

fn append_breaks_debug(out: &mut String, owner: &LayoutBox<'_, '_>, measurer: &dyn TextMeasurer) {
    if owner.flow_participation().out_of_flow_kind().is_some() {
        return;
    }
    if owner.establishes_inline_formatting_context() {
        writeln!(out, "context={}", box_id_debug_label(owner.box_id())).expect("write snapshot");
        out.push_str(&layout_document_break_trace(
            measurer,
            content_box_for_debug(owner),
            owner,
        ));
    }
    for child in &owner.children {
        append_breaks_debug(out, child, measurer);
    }
}

impl LayoutPhaseOutput<'_, '_> {
    /// Internal evidence for document lines before atomic paint placement.
    /// Replay uses the caller's layout measurer and omits document text.
    pub fn to_inline_lines_debug_snapshot(&self, measurer: &dyn TextMeasurer) -> String {
        let mut out = String::from("version: 2\nlayout-inline-lines\n");
        append_inline_lines(&mut out, self.root(), measurer);
        out
    }
}

fn append_inline_lines(out: &mut String, owner: &LayoutBox<'_, '_>, measurer: &dyn TextMeasurer) {
    if owner.flow_participation().out_of_flow_kind().is_some() {
        return;
    }
    if owner.establishes_inline_formatting_context() {
        let rect = content_box_for_debug(owner);
        let lines = layout_document_debug_lines(measurer, rect, owner);
        writeln!(
            out,
            "context={} source={} width={:.2} lines={}",
            box_id_debug_label(owner.box_id()),
            layout_box_source_debug_label(owner.source),
            rect.width,
            lines.len(),
        )
        .expect("write snapshot");
        append_lines_debug(out, &lines);
    }
    for child in &owner.children {
        append_inline_lines(out, child, measurer);
    }
}

pub(crate) fn append_lines_debug(out: &mut String, lines: &[LineBox<'_, '_>]) {
    for (index, line) in lines.iter().enumerate() {
        let end = match line.end {
            LineEnd::SoftWrap => "soft-wrap",
            LineEnd::ForcedBreak => "forced-break",
            LineEnd::EndOfContent => "end-of-content",
        };
        write!(
            out,
            "  line={index} {} baseline={:.2} ascent={:.2} descent={:.2} end={end}",
            rectangle_debug_label(line.rect),
            line.baseline,
            line.ascent,
            line.descent,
        )
        .expect("write snapshot");
        if let Some(band) = line.float_available {
            write!(out, " available=({})", rectangle_debug_label(band)).expect("write snapshot");
        }
        out.push('\n');
        for fragment in &line.fragments {
            match &fragment.kind {
                InlineFragment::Text {
                    container,
                    source,
                    text,
                    ..
                } => {
                    let container = box_id_debug_label(container.expect("document text owner"));
                    let source = box_id_debug_label(source.expect("document text source"));
                    write!(
                        out,
                        "    text box={source} container={container} bytes={}",
                        text.len()
                    )
                }
                InlineFragment::Container {
                    layout,
                    first,
                    last,
                } => write!(
                    out,
                    "    inline box={} first={first} last={last}",
                    box_id_debug_label(layout.box_id()),
                ),
                InlineFragment::Box { layout, .. } => {
                    let id = layout.expect("document atomic source").box_id();
                    write!(out, "    atomic box={}", box_id_debug_label(id))
                }
                InlineFragment::Replaced { kind, layout, .. } => {
                    let id = layout.expect("document replaced source").box_id();
                    write!(
                        out,
                        "    replaced box={} kind={}",
                        box_id_debug_label(id),
                        replaced_kind_debug_label(Some(*kind)),
                    )
                }
            }
            .expect("write snapshot");
            writeln!(
                out,
                " advance=({}) paint=({}) baseline={:.2}",
                rectangle_debug_label(fragment.advance_rect.rect()),
                rectangle_debug_label(fragment.paint_rect.rect()),
                fragment.baseline,
            )
            .expect("write snapshot");
        }
    }
}
