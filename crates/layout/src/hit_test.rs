use crate::{
    BoxKind, BoxSource, LayoutBox, Rectangle, ReplacedKind, TextMeasurer,
    inline::{InlineAction, InlineActionKind, InlineFragment, layout_inline_content_for_paint},
};
use css::Display;
use html::{Node, internal::Id};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    Text,
    Link,
    Input,
    Checkbox,
    Radio,
    Image,
    Button,
    Select,
    InlineBlockBox,
    BlockBox,
}

#[derive(Clone, Debug)]
pub struct HitResult {
    pub node_id: Id, // action target id (link/input/img/etc.)
    /// DOM text node hit within the formatting host, when available.
    pub text_node_id: Option<Id>,
    pub kind: HitKind,
    pub fragment_rect: Rectangle, // in layout coords
    pub local_pos: (f32, f32),    // point - fragment_rect.min
    pub href: Option<String>,
}

fn point_in_rect(p: (f32, f32), r: Rectangle) -> bool {
    let (x, y) = p;
    x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height
}

/// Engine hit-test in *layout coordinates* (same coordinate system as LayoutBox::rect)
pub fn hit_test<'style_tree, 'dom>(
    root: &'style_tree LayoutBox<'style_tree, 'dom>,
    point: (f32, f32),
    measurer: &dyn TextMeasurer,
) -> Option<HitResult> {
    hit_test_box(root, point, measurer)
}

fn hit_test_box<'style_tree, 'dom>(
    node: &'style_tree LayoutBox<'style_tree, 'dom>,
    point: (f32, f32),
    measurer: &dyn TextMeasurer,
) -> Option<HitResult> {
    let rect = node.border_box()?;
    if matches!(node.source, BoxSource::EmptyRoot) || !point_in_rect(point, rect) {
        return None;
    }

    // 1) inline fragments first (text/link/replaced/inline-block)
    if let Some(hit) = hit_test_inline_fragments(node, point, measurer) {
        return Some(hit);
    }

    // 2) then recurse into children (reverse order = later painted on top)
    for child in node.children.iter().rev() {
        if matches!(
            child.kind,
            BoxKind::Inline | BoxKind::InlineBlock | BoxKind::ReplacedInline
        ) {
            continue; // these are handled by inline fragments
        }
        if let Some(hit) = hit_test_box(child, point, measurer) {
            return Some(hit);
        }
    }

    // The unoccupied area of an anonymous run can overlap a float painted
    // by a sibling. Let block traversal check that float before falling back.
    if node.is_anonymous() && node.line_floats.is_some() {
        return None;
    }

    // 3) fallback: this block
    Some(HitResult {
        node_id: node.node_id(),
        text_node_id: None,
        kind: if node.has_float_placement() && node.is_image() {
            HitKind::Image
        } else {
            HitKind::BlockBox
        },
        fragment_rect: rect,
        local_pos: (point.0 - rect.x, point.1 - rect.y),
        href: None,
    })
}

fn hit_test_inline_fragments<'style_tree, 'dom>(
    layout: &'style_tree LayoutBox<'style_tree, 'dom>,
    point: (f32, f32),
    measurer: &dyn TextMeasurer,
) -> Option<HitResult> {
    match layout.node.node {
        Node::Element { .. } => {
            if layout.style.display() == Display::Inline
                && !layout.has_absolute_placement()
                && !layout.has_float_placement()
            {
                return None;
            }
        }
        Node::Document { .. } => return None,
        _ => return None,
    }

    let block_rect = layout.visual_content_rect();
    if !point_in_rect(point, block_rect) {
        return None;
    }

    let lines = layout_inline_content_for_paint(measurer, block_rect, layout);

    for line in &lines {
        for frag in &line.fragments {
            if !point_in_rect(point, frag.paint_rect.rect()) {
                continue;
            }

            let paint_rect = frag.paint_rect.rect();
            let local_pos = (point.0 - paint_rect.x, point.1 - paint_rect.y);

            match &frag.kind {
                InlineFragment::Container { .. } => continue,
                InlineFragment::Text { action, source, .. } => {
                    if let Some((link_id, href)) = as_link(action) {
                        return Some(HitResult {
                            node_id: link_id,
                            text_node_id: source.map(|source| source.node_id),
                            kind: HitKind::Link,
                            fragment_rect: paint_rect,
                            local_pos,
                            href,
                        });
                    }

                    return Some(HitResult {
                        node_id: layout.node_id(),
                        text_node_id: source.map(|source| source.node_id),
                        kind: HitKind::Text,
                        fragment_rect: paint_rect,
                        local_pos,
                        href: None,
                    });
                }

                InlineFragment::Box {
                    layout: frag_layout,
                    action,
                    ..
                } => {
                    // If box is inside <a>, clicking it should be a link click.
                    if let Some((link_id, href)) = as_link(action) {
                        return Some(HitResult {
                            node_id: link_id,
                            text_node_id: None,
                            kind: HitKind::Link,
                            fragment_rect: paint_rect,
                            local_pos,
                            href,
                        });
                    }

                    let id = frag_layout.map_or(layout.node_id(), |lb| lb.node_id());
                    return Some(HitResult {
                        node_id: id,
                        text_node_id: None,
                        kind: HitKind::InlineBlockBox,
                        fragment_rect: paint_rect,
                        local_pos,
                        href: None,
                    });
                }

                InlineFragment::Replaced {
                    kind,
                    layout: frag_layout,
                    action,
                    ..
                } => {
                    // If replaced is inside <a>, it’s a link click
                    if let Some((link_id, href)) = as_link(action) {
                        return Some(HitResult {
                            node_id: link_id,
                            text_node_id: None,
                            kind: HitKind::Link,
                            fragment_rect: paint_rect,
                            local_pos,
                            href,
                        });
                    }

                    let id = frag_layout.map_or(layout.node_id(), |lb| lb.node_id());
                    let hit_kind = match kind {
                        ReplacedKind::Img => HitKind::Image,
                        ReplacedKind::InputText => HitKind::Input,
                        ReplacedKind::TextArea => HitKind::Input,
                        ReplacedKind::InputCheckbox => HitKind::Checkbox,
                        ReplacedKind::InputRadio => HitKind::Radio,
                        ReplacedKind::Button => HitKind::Button,
                        ReplacedKind::Select => HitKind::Select,
                    };

                    return Some(HitResult {
                        node_id: id,
                        text_node_id: None,
                        kind: hit_kind,
                        fragment_rect: paint_rect,
                        local_pos,
                        href: None,
                    });
                }
            }
        }
    }

    None
}

fn as_link(action: &Option<InlineAction>) -> Option<(Id, Option<String>)> {
    match action {
        Some(InlineAction {
            target,
            kind: InlineActionKind::Link,
            href,
        }) => {
            let href = href.as_ref().map(|s| s.as_ref().to_string());
            Some((*target, href))
        }
        _ => None,
    }
}
