//! Resolve flattened inline ownership before AB4 can emit a negative child.
//! All references here expire with one walk, including on retained replay.
use layout::LayoutBox;

use super::image_placement::{Clips, Offset, PlacedClip, PlacedRect, box_placed, fragment_owned};
use super::{
    PaintArtifact, PaintClip, PaintNode, PaintPrimitive as P, PaintSource, StackingContextId,
    StackingContextNode, StackingContextTree, StackingOrderSlot,
};

pub(super) enum Event<'a, 's, 'd> {
    Context(&'a StackingContextNode),
    ContextBackground(PaintSource),
    Node(PaintSource, bool),
    Begin(PlacedClip, bool),
    End(PlacedClip),
    Draw {
        primitive: &'a P,
        layout: &'a LayoutBox<'s, 'd>,
        offset: Offset,
        clip: Option<egui::Rect>,
    },
}

type Emit<'a, 's, 'd, 'f> = dyn FnMut(usize, Event<'a, 's, 'd>) + 'f;

enum Unit<'a> {
    Primitive(&'a P),
    InlineDecoration(&'a P, PaintSource),
    Atomic(usize),
}

struct Entry<'a, 's, 'd> {
    node: &'a PaintNode,
    layout: &'a LayoutBox<'s, 'd>,
    parent: Option<usize>,
    context: StackingContextId,
    placement: Option<usize>,
    inherited: Clips,
    contents: Clips,
    own_clip: Option<PlacedClip>,
    omitted: bool,
    // The marker is in the formatting host's coordinate system.
    marker: Option<(&'a P, usize)>,
    inline: Vec<Unit<'a>>,
}

struct Sequence<'a, 's, 'd> {
    entries: Vec<Entry<'a, 's, 'd>>,
    // Only atomic placements need a cumulative translation. Descendants
    // share it by index, including those emitted by another context.
    placements: Vec<Offset>,
    tree: &'a StackingContextTree,
    // AA8 alone serializes explicit re-entry into ancestor clip scopes.
    replay_ancestor_clips: bool,
}

#[cfg(test)]
thread_local! {
    pub(super) static FAIL_NEXT_INDEX: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn walk<'a, 's, 'd>(
    root: &'a LayoutBox<'s, 'd>,
    artifact: &'a PaintArtifact,
    origin: [f32; 2],
    replay_ancestor_clips: bool,
    mut emit: impl FnMut(usize, Event<'a, 's, 'd>),
) -> Option<usize> {
    let mut sequence = Sequence {
        entries: Vec::new(),
        placements: Vec::new(),
        tree: artifact.stacking_contexts(),
        replay_ancestor_clips,
    };
    sequence.index(root, artifact.tree().root(), None)?;
    let unplaced = sequence.prepare(origin)?;
    sequence.context(sequence.tree.root_id(), 0, &mut emit);
    Some(unplaced)
}

impl<'a, 's, 'd> Sequence<'a, 's, 'd> {
    fn index(
        &mut self,
        layout: &'a LayoutBox<'s, 'd>,
        node: &'a PaintNode,
        parent: Option<usize>,
    ) -> Option<()> {
        let id = self.entries.len();
        if node.source().box_id != id
            || node.source() != PaintSource::from_layout(layout)
            || node.children().len() != layout.children.len()
        {
            return None;
        }
        #[cfg(test)]
        if FAIL_NEXT_INDEX.replace(false) {
            return None;
        }
        self.entries.try_reserve(1).ok()?;
        self.entries.push(Entry {
            node,
            layout,
            parent,
            context: self.tree.root_id(),
            placement: None,
            inherited: Clips::default(),
            contents: Clips::default(),
            own_clip: None,
            omitted: false,
            marker: None,
            inline: Vec::new(),
        });
        for (child, paint) in layout.children.iter().zip(node.children()) {
            self.index(child, paint, Some(id))?;
        }
        Some(())
    }

    fn offset(&self, placement: Option<usize>) -> Offset {
        placement.map(|i| self.placements[i]).unwrap_or_default()
    }

    fn prepare(&mut self, origin: [f32; 2]) -> Option<usize> {
        let mut unplaced = 0;
        for context in self.tree.contexts() {
            for item in context.items() {
                self.entries.get_mut(item.source().box_id)?.context = context.id();
            }
        }
        // Box IDs are generated in preorder. A host discovers all its own
        // inline anchors before any of those descendants are visited.
        for id in 0..self.entries.len() {
            let entry = &self.entries[id];
            let mut placement = None;
            let mut inherited = Clips::default();
            let mut omitted = false;
            if let Some(parent) = entry.parent {
                let parent = &self.entries[parent];
                inherited = parent.contents;
                placement = parent.placement;
                // Replaced fragments paint their own contents, including button labels.
                // Exclude internal boxes before any child context can execute.
                let replaced = matches!(parent.marker, Some((P::Replaced(_), _)));
                omitted = parent.omitted || replaced;
            }
            let image = matches!(
                entry.layout.replaced_presentation(),
                Some(layout::ReplacedElementPresentation::Image(_))
            );
            if entry.layout.border_box().is_none() {
                self.entries[id].omitted = true;
                unplaced += usize::from(image);
                continue;
            }
            if let Some((marker, host)) = entry.marker {
                let rect = match marker {
                    P::InlineBox(b) => b.rect,
                    P::Replaced(r) => r.rect,
                    _ => return None,
                };
                let offset = self.offset(self.entries[host].placement);
                if let Some(placed) = offset.anchor(rect, entry.layout.rect) {
                    self.placements.try_reserve(1).ok()?;
                    placement = Some(self.placements.len());
                    self.placements.push(placed);
                } else {
                    omitted = true;
                }
            } else if fragment_owned(entry.layout) || (image && !box_placed(entry.layout)) {
                omitted = true;
            }
            let primitives = entry.node.primitives();
            let own_clip = primitives.iter().find_map(|p| match p {
                P::Clip(clip) => {
                    let offset = self.offset(placement);
                    let rect = offset.place(clip.rect);
                    Some(PlacedClip {
                        clip: PaintClip { rect, ..*clip },
                        rect: PlacedRect::border(
                            entry.layout,
                            clip.rect,
                            offset.with_origin(origin),
                        ),
                    })
                }
                _ => None,
            });
            let entry = &mut self.entries[id];
            entry.placement = placement;
            entry.inherited = inherited;
            entry.own_clip = own_clip;
            entry.contents = own_clip.map_or(inherited, |clip| inherited.with(clip));
            entry.omitted = omitted;
            if !omitted {
                self.route(id, primitives)?;
            } else if image {
                unplaced += 1;
            }
        }
        Some(unplaced)
    }

    fn route(&mut self, host: usize, primitives: &'a [P]) -> Option<()> {
        let host_context = self.entries[host].context;
        for primitive in primitives {
            let (owner, unit) = match primitive {
                P::ColumnRule(_) => (host, Unit::Primitive(primitive)),
                P::Text(text) => (text.container.unwrap_or(host), Unit::Primitive(primitive)),
                P::TextDecoration(stroke) => {
                    (stroke.container.unwrap_or(host), Unit::Primitive(primitive))
                }
                P::InlineBox(super::PaintInlineBox { source, .. })
                | P::Replaced(super::PaintReplaced { source, .. }) => {
                    let source = (*source)?;
                    let owner = source.box_id;
                    if owner == host {
                        // Box-owned image. There is no parent fragment.
                        (host, Unit::Primitive(primitive))
                    } else {
                        let target = self.entries.get_mut(owner)?;
                        if owner < host || target.node.source() != source || target.marker.is_some()
                        {
                            return None;
                        }
                        target.marker = Some((primitive, host));
                        (owner, Unit::Atomic(owner))
                    }
                }
                P::Background(super::PaintBackground { source, .. })
                | P::Border(super::PaintBorder { source, .. })
                    if source.box_id != host =>
                {
                    if self.entries.get(source.box_id)?.node.source() != *source {
                        return None;
                    }
                    (source.box_id, Unit::InlineDecoration(primitive, *source))
                }
                _ => continue,
            };
            let context = self.entries.get(owner)?.context;
            let destination = if context == host_context {
                host
            } else {
                let root = self.tree.context(context)?.source().paint_source().box_id;
                if root == owner && matches!(unit, Unit::Atomic(_)) {
                    // Its own ContextSource slot consumes the marker.
                    continue;
                }
                root
            };
            let segment = &mut self.entries.get_mut(destination)?.inline;
            segment.try_reserve(1).ok()?;
            segment.push(unit);
        }
        Some(())
    }

    fn context(&self, id: StackingContextId, depth: usize, emit: &mut Emit<'a, 's, 'd, '_>) {
        let mut background_drawn = false;
        for slot in self.tree.ordered_slots(id) {
            match slot {
                StackingOrderSlot::ChildContext(child) => {
                    if let Some(context) = self.tree.context(child)
                        && !self.entries[context.source().paint_source().box_id].omitted
                    {
                        emit(depth, Event::Context(context));
                        self.context(child, depth + 1, emit);
                    }
                }
                StackingOrderSlot::ContextBackground(source) => {
                    self.with_ancestor_clips(source.box_id, depth, emit, |emit| {
                        emit(depth, Event::ContextBackground(source));
                        self.box_background_and_border(&self.entries[source.box_id], depth, emit);
                    });
                    background_drawn = true;
                }
                StackingOrderSlot::ContextSource(source) => {
                    self.with_ancestor_clips(source.box_id, depth, emit, |emit| {
                        self.node(source.box_id, depth, false, background_drawn, emit);
                    });
                }
            }
        }
    }

    fn with_ancestor_clips(
        &self,
        id: usize,
        depth: usize,
        emit: &mut Emit<'a, 's, 'd, '_>,
        draw: impl FnOnce(&mut Emit<'a, 's, 'd, '_>),
    ) {
        let entry = &self.entries[id];
        if entry.omitted {
            return;
        }
        let mut next = if self.replay_ancestor_clips {
            entry.inherited.nearest
        } else {
            None
        };
        self.begin_ancestors(next, depth, emit);
        draw(emit);
        while let Some(index) = next {
            let ancestor = &self.entries[index];
            if let Some(clip) = ancestor.own_clip {
                emit(depth, Event::End(clip));
            }
            next = ancestor.inherited.nearest;
        }
    }

    fn box_background_and_border(
        &self,
        entry: &Entry<'a, 's, 'd>,
        depth: usize,
        emit: &mut Emit<'a, 's, 'd, '_>,
    ) {
        for primitive in entry.node.primitives() {
            if matches!(primitive,
                P::Background(super::PaintBackground { source, .. })
                | P::Border(super::PaintBorder { source, .. }) if *source == entry.node.source())
            {
                emit(
                    depth,
                    Event::Draw {
                        primitive,
                        layout: entry.layout,
                        offset: self.offset(entry.placement),
                        clip: entry.inherited.effective,
                    },
                );
            }
        }
    }

    fn begin_ancestors(&self, next: Option<usize>, depth: usize, emit: &mut Emit<'a, 's, 'd, '_>) {
        if let Some(index) = next {
            let ancestor = &self.entries[index];
            self.begin_ancestors(ancestor.inherited.nearest, depth, emit);
            if let Some(clip) = ancestor.own_clip {
                emit(depth, Event::Begin(clip, false));
            }
        }
    }

    fn node(
        &self,
        id: usize,
        depth: usize,
        child: bool,
        background_drawn: bool,
        emit: &mut Emit<'a, 's, 'd, '_>,
    ) {
        let entry = &self.entries[id];
        if entry.omitted {
            return;
        }
        let layout = entry.layout;
        let offset = self.offset(entry.placement);
        let marker = entry
            .marker
            .map(|(primitive, host)| (primitive, self.offset(self.entries[host].placement)));
        let clip = entry.inherited.effective;
        emit(depth, Event::Node(entry.node.source(), child));
        if let Some((primitive @ P::InlineBox(_), offset)) = marker {
            emit(
                depth,
                Event::Draw {
                    primitive,
                    layout,
                    offset,
                    clip,
                },
            );
        }
        if !background_drawn {
            self.box_background_and_border(entry, depth, emit);
        }
        if layout.list_marker.is_some()
            && let Some(primitive) = entry
                .node
                .primitives()
                .iter()
                .find(|p| matches!(p, P::ListMarker(_)))
        {
            emit(
                depth,
                Event::Draw {
                    primitive,
                    layout,
                    offset,
                    clip,
                },
            );
        }
        if let Some(clip) = entry.own_clip {
            emit(depth, Event::Begin(clip, true));
        }
        let content_clip = entry.contents.effective;
        if let Some((primitive @ P::Replaced(_), offset)) = marker {
            emit(
                depth,
                Event::Draw {
                    primitive,
                    layout,
                    offset,
                    clip: content_clip,
                },
            );
        }
        for unit in &entry.inline {
            match unit {
                Unit::Atomic(target) => self.node(*target, depth + 1, true, false, emit),
                Unit::InlineDecoration(primitive, source) => emit(
                    depth,
                    Event::Draw {
                        primitive,
                        layout: self.entries[source.box_id].layout,
                        offset,
                        clip: content_clip,
                    },
                ),
                Unit::Primitive(primitive) => emit(
                    depth,
                    Event::Draw {
                        primitive,
                        layout,
                        offset,
                        clip: content_clip,
                    },
                ),
            }
        }
        for index in entry.node.child_indices_in_paint_order() {
            let index = entry.node.children()[index].source().box_id;
            let target = &self.entries[index];
            if target.context == entry.context && target.marker.is_none() {
                self.node(index, depth + 1, true, false, emit);
            }
        }
        if let Some(clip) = entry.own_clip {
            emit(depth, Event::End(clip));
        }
        for primitive in entry.node.post_primitives() {
            emit(
                depth,
                Event::Draw {
                    primitive,
                    layout,
                    offset,
                    clip,
                },
            );
        }
    }
}
