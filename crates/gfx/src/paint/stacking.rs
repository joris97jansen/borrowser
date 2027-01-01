use std::fmt::Write;

use css::ZIndex;
use layout::{LayoutBox, PositioningScheme};

use super::{PaintNode, PaintSource};

/// Frame-local identity for a paint-owned stacking context.
///
/// IDs are assigned deterministically while building `StackingContextTree` from
/// the layout output. They are not compositor layer IDs, retained scene IDs, or
/// backend resource handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackingContextId(usize);

impl StackingContextId {
    pub const ROOT: Self = Self(0);

    pub fn index(self) -> usize {
        self.0
    }
}

/// Paint-owned, frame-local stacking context representation.
///
/// Child contexts originate at positioned boxes and eligible static Flexbox
/// and Grid items with an integer `z-index`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackingContextTree {
    root: StackingContextId,
    contexts: Vec<StackingContextNode>,
}

impl StackingContextTree {
    pub(super) fn from_layout(root: &LayoutBox<'_, '_>, paint: &PaintNode) -> Self {
        let root_source = PaintSource::from_layout(root);
        let root_node = StackingContextNode {
            id: StackingContextId::ROOT,
            parent: None,
            source: StackingContextSource::RootDocument(root_source),
            order_key: StackingOrderKey::root(),
            children: Vec::new(),
            items: Vec::new(),
        };

        let mut tree = Self {
            root: StackingContextId::ROOT,
            contexts: vec![root_node],
        };
        let mut next_tree_order = 0;
        collect_context_contents(
            root,
            paint,
            StackingContextId::ROOT,
            &mut tree,
            &mut next_tree_order,
        );

        tree
    }

    pub fn root_id(&self) -> StackingContextId {
        self.root
    }

    pub fn root(&self) -> &StackingContextNode {
        &self.contexts[self.root.index()]
    }

    pub fn contexts(&self) -> &[StackingContextNode] {
        &self.contexts
    }

    pub fn context(&self, id: StackingContextId) -> Option<&StackingContextNode> {
        self.contexts.get(id.index())
    }

    pub fn context_for_source(&self, source: PaintSource) -> Option<StackingContextId> {
        self.contexts.iter().find_map(|context| {
            context
                .items
                .iter()
                .any(|item| item.source == source)
                .then_some(context.id)
        })
    }

    pub fn context_id_for_source_context(&self, source: PaintSource) -> Option<StackingContextId> {
        self.contexts
            .iter()
            .find_map(|context| (context.source.paint_source() == source).then_some(context.id))
    }

    pub fn child_contexts_for_layer(
        &self,
        parent: StackingContextId,
        layer: StackingLayerKind,
    ) -> Vec<&StackingContextNode> {
        let mut children = self
            .context(parent)
            .map(|context| {
                context
                    .children
                    .iter()
                    .filter_map(|child| self.context(*child))
                    .filter(|child| child.order_key.layer == layer)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        children.sort_by_key(|context| context.order_key);
        children
    }

    /// Background and border of the context source precede negative-z
    /// child contexts. Merge them into the source slot when there are none.
    pub fn ordered_slots(&self, context: StackingContextId) -> Vec<StackingOrderSlot> {
        let Some(node) = self.context(context) else {
            return Vec::new();
        };
        let source = node.source.paint_source();
        let mut slots = Vec::new();

        self.push_child_context_slots(context, StackingLayerKind::NegativeZIndex, &mut slots);
        if !slots.is_empty() {
            slots.insert(0, StackingOrderSlot::ContextBackground(source));
        }
        slots.push(StackingOrderSlot::ContextSource(source));
        self.push_child_context_slots(context, StackingLayerKind::ZeroZIndex, &mut slots);
        self.push_child_context_slots(context, StackingLayerKind::PositiveZIndex, &mut slots);

        slots
    }

    pub fn source_starts_external_context(
        &self,
        owner_context: StackingContextId,
        source: PaintSource,
    ) -> bool {
        self.context_id_for_source_context(source)
            .is_some_and(|context| context != owner_context)
    }

    fn push_child_context_slots(
        &self,
        parent: StackingContextId,
        layer: StackingLayerKind,
        slots: &mut Vec<StackingOrderSlot>,
    ) {
        slots.extend(
            self.child_contexts_for_layer(parent, layer)
                .into_iter()
                .map(|context| StackingOrderSlot::ChildContext(context.id)),
        );
    }

    pub fn to_debug_snapshot(&self) -> String {
        let mut out = String::new();
        writeln!(&mut out, "version: 2").expect("write stacking context snapshot");
        writeln!(&mut out, "stacking-context-tree").expect("write stacking context snapshot");
        writeln!(&mut out, "root-context: {}", self.root.index())
            .expect("write stacking context snapshot");
        for context in &self.contexts {
            context
                .append_debug_snapshot(&mut out, 0)
                .expect("write stacking context snapshot");
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackingContextNode {
    id: StackingContextId,
    parent: Option<StackingContextId>,
    source: StackingContextSource,
    order_key: StackingOrderKey,
    children: Vec<StackingContextId>,
    items: Vec<StackablePaintItem>,
}

impl StackingContextNode {
    pub fn id(&self) -> StackingContextId {
        self.id
    }

    pub fn parent(&self) -> Option<StackingContextId> {
        self.parent
    }

    pub fn source(&self) -> StackingContextSource {
        self.source
    }

    pub fn order_key(&self) -> StackingOrderKey {
        self.order_key
    }

    pub fn children(&self) -> &[StackingContextId] {
        &self.children
    }

    pub fn items(&self) -> &[StackablePaintItem] {
        &self.items
    }

    fn append_debug_snapshot(&self, out: &mut String, depth: usize) -> std::fmt::Result {
        let indent = "  ".repeat(depth);
        writeln!(
            out,
            "{}context id={} parent={} source={} layer={} z-index={} tree-order={} children={} items={}",
            indent,
            self.id.index(),
            optional_context_debug_label(self.parent),
            self.source.to_debug_label(),
            self.order_key.layer.debug_label(),
            optional_z_index_debug_label(self.order_key.z_index),
            self.order_key.tree_order,
            self.children.len(),
            self.items.len()
        )?;
        for item in &self.items {
            writeln!(
                out,
                "{}  item source={} context={} layer={} z-index={} tree-order={}",
                indent,
                paint_source_debug_label(item.source),
                item.context.index(),
                item.order_key.layer.debug_label(),
                optional_z_index_debug_label(item.order_key.z_index),
                item.order_key.tree_order
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackingContextSource {
    RootDocument(PaintSource),
    PositionedElement(PaintSource),
    StaticLayoutItem(PaintSource),
}

impl StackingContextSource {
    pub fn paint_source(self) -> PaintSource {
        match self {
            Self::RootDocument(source)
            | Self::PositionedElement(source)
            | Self::StaticLayoutItem(source) => source,
        }
    }

    fn to_debug_label(self) -> String {
        match self {
            Self::RootDocument(source) => {
                format!("root-document({})", paint_source_debug_label(source))
            }
            Self::PositionedElement(source) => {
                format!("positioned-element({})", paint_source_debug_label(source))
            }
            Self::StaticLayoutItem(source) => {
                format!("static-layout-item({})", paint_source_debug_label(source))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackablePaintItem {
    source: PaintSource,
    context: StackingContextId,
    order_key: StackingOrderKey,
}

impl StackablePaintItem {
    pub fn source(self) -> PaintSource {
        self.source
    }

    pub fn context(self) -> StackingContextId {
        self.context
    }

    pub fn order_key(self) -> StackingOrderKey {
        self.order_key
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackingOrderSlot {
    ContextBackground(PaintSource),
    ChildContext(StackingContextId),
    ContextSource(PaintSource),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StackingLayerKind {
    NegativeZIndex,
    NormalFlow,
    ZeroZIndex,
    PositiveZIndex,
}

impl StackingLayerKind {
    pub fn debug_label(self) -> &'static str {
        match self {
            Self::NegativeZIndex => "negative-z-index",
            Self::NormalFlow => "normal-flow",
            Self::ZeroZIndex => "zero-z-index",
            Self::PositiveZIndex => "positive-z-index",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StackingOrderKey {
    layer: StackingLayerKind,
    z_index: Option<i32>,
    tree_order: usize,
}

impl StackingOrderKey {
    fn root() -> Self {
        Self {
            layer: StackingLayerKind::NormalFlow,
            z_index: None,
            tree_order: 0,
        }
    }

    fn normal_flow(tree_order: usize) -> Self {
        Self {
            layer: StackingLayerKind::NormalFlow,
            z_index: None,
            tree_order,
        }
    }

    fn from_z_index(z_index: i32, tree_order: usize) -> Self {
        let layer = match z_index.cmp(&0) {
            std::cmp::Ordering::Less => StackingLayerKind::NegativeZIndex,
            std::cmp::Ordering::Equal => StackingLayerKind::ZeroZIndex,
            std::cmp::Ordering::Greater => StackingLayerKind::PositiveZIndex,
        };

        Self {
            layer,
            z_index: Some(z_index),
            tree_order,
        }
    }

    pub fn layer(self) -> StackingLayerKind {
        self.layer
    }

    pub fn z_index(self) -> Option<i32> {
        self.z_index
    }

    pub fn tree_order(self) -> usize {
        self.tree_order
    }
}

fn collect_context_contents(
    layout: &LayoutBox<'_, '_>,
    paint: &PaintNode,
    current_context: StackingContextId,
    tree: &mut StackingContextTree,
    next_tree_order: &mut usize,
) {
    let tree_order = *next_tree_order;
    *next_tree_order += 1;
    let source = paint.source();
    let z_index = child_context_z_index(layout);
    let is_root = source == tree.root().source.paint_source();
    let context = if !is_root && let Some(z_index) = z_index {
        let id = StackingContextId(tree.contexts.len());
        tree.contexts[current_context.index()].children.push(id);
        let source = if layout.positioning_scheme() == PositioningScheme::Static {
            StackingContextSource::StaticLayoutItem(source)
        } else {
            StackingContextSource::PositionedElement(source)
        };
        tree.contexts.push(StackingContextNode {
            id,
            parent: Some(current_context),
            source,
            order_key: StackingOrderKey::from_z_index(z_index, tree_order),
            children: Vec::new(),
            items: Vec::new(),
        });
        id
    } else {
        current_context
    };

    if !is_root || z_index.is_none() {
        tree.contexts[context.index()]
            .items
            .push(StackablePaintItem {
                source,
                context,
                order_key: StackingOrderKey::normal_flow(tree_order),
            });
    }

    for index in paint.child_indices_in_paint_order() {
        collect_context_contents(
            &layout.children[index],
            &paint.children()[index],
            context,
            tree,
            next_tree_order,
        );
    }
}

fn child_context_z_index(layout: &LayoutBox<'_, '_>) -> Option<i32> {
    let z_index = if layout.positioning_scheme() == PositioningScheme::Static {
        layout.flex_or_grid_item_z_index()?
    } else {
        layout.style.z_index()
    };
    match z_index {
        ZIndex::Auto => None,
        ZIndex::Integer(value) => Some(value),
    }
}

fn optional_context_debug_label(id: Option<StackingContextId>) -> String {
    match id {
        Some(id) => id.index().to_string(),
        None => "none".to_string(),
    }
}

fn optional_z_index_debug_label(z_index: Option<i32>) -> String {
    match z_index {
        Some(value) => value.to_string(),
        None => "auto".to_string(),
    }
}

fn paint_source_debug_label(source: PaintSource) -> String {
    format!(
        "box={} node={} anonymous={}",
        source.box_id, source.node_id.0, source.anonymous
    )
}
