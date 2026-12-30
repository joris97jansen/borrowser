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
    InlineBlockBox,
    BlockBox,
}

#[derive(Clone, Debug)]
pub struct HitResult {
    pub node_id: Id, // action target id (link/input/img/etc.)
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

    // 3) fallback: this block
    Some(HitResult {
        node_id: node.node_id(),
        kind: HitKind::BlockBox,
        fragment_rect: node.rect,
        local_pos: (point.0 - node.rect.x, point.1 - node.rect.y),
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
            if matches!(layout.style.display(), Display::Inline) {
                return None;
            }
        }
        Node::Document { .. } => return None,
        _ => return None,
    }

    let (content_x, content_width) = layout.content_x_and_width();
    let content_top = layout.content_y();
    let content_h = layout.content_height();

    let block_rect = Rectangle {
        x: content_x,
        y: content_top,
        width: content_width,
        height: content_h,
    };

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
                InlineFragment::Text { action, .. } => {
                    if let Some((link_id, href)) = as_link(action) {
                        return Some(HitResult {
                            node_id: link_id,
                            kind: HitKind::Link,
                            fragment_rect: paint_rect,
                            local_pos,
                            href,
                        });
                    }

                    return Some(HitResult {
                        node_id: layout.node_id(),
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
                            kind: HitKind::Link,
                            fragment_rect: paint_rect,
                            local_pos,
                            href,
                        });
                    }

                    let id = frag_layout.map_or(layout.node_id(), |lb| lb.node_id());
                    return Some(HitResult {
                        node_id: id,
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
                    };

                    return Some(HitResult {
                        node_id: id,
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
