use super::types::PropertyId;
use std::fmt::Write;

/// Engine-owned identifier for one supported CSS shorthand property.
///
/// Shorthands are intentionally separate from `PropertyId`: only longhands
/// enter the supported longhand registry, computed style, and invalidation
/// metadata. A shorthand may only contribute by expanding into registered
/// longhands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum ShorthandId {
    Outline,
    Inset,
    PageBreakAfter,
    PageBreakBefore,
    PageBreakInside,
    FlexFlow,
    Flex,
    Gap,
    GridGap,
    GridRowGap,
    GridColumnGap,
    GridRow,
    GridColumn,
    GridArea,
    Columns,
    ColumnRule,
    Background,
    Border,
    BorderBottom,
    BorderLeft,
    BorderRight,
    BorderTop,
    BorderColor,
    BorderStyle,
    BorderWidth,
    BorderRadius,
}

impl ShorthandId {
    pub const ALL: [Self; 26] = [
        Self::Outline,
        Self::Inset,
        Self::PageBreakAfter,
        Self::PageBreakBefore,
        Self::PageBreakInside,
        Self::FlexFlow,
        Self::Flex,
        Self::Gap,
        Self::GridGap,
        Self::GridRowGap,
        Self::GridColumnGap,
        Self::GridRow,
        Self::GridColumn,
        Self::GridArea,
        Self::Columns,
        Self::ColumnRule,
        Self::Background,
        Self::Border,
        Self::BorderBottom,
        Self::BorderLeft,
        Self::BorderRight,
        Self::BorderTop,
        Self::BorderColor,
        Self::BorderStyle,
        Self::BorderWidth,
        Self::BorderRadius,
    ];

    pub const fn as_index(self) -> usize {
        match self {
            Self::Outline => 0,
            Self::Inset => 1,
            Self::PageBreakAfter => 2,
            Self::PageBreakBefore => 3,
            Self::PageBreakInside => 4,
            Self::FlexFlow => 5,
            Self::Flex => 6,
            Self::Gap => 7,
            Self::GridGap => 8,
            Self::GridRowGap => 9,
            Self::GridColumnGap => 10,
            Self::GridRow => 11,
            Self::GridColumn => 12,
            Self::GridArea => 13,
            Self::Columns => 14,
            Self::ColumnRule => 15,
            Self::Background => 16,
            Self::Border => 17,
            Self::BorderBottom => 18,
            Self::BorderLeft => 19,
            Self::BorderRight => 20,
            Self::BorderTop => 21,
            Self::BorderColor => 22,
            Self::BorderStyle => 23,
            Self::BorderWidth => 24,
            Self::BorderRadius => 25,
        }
    }

    pub fn name(self) -> &'static str {
        shorthand_registry().get(self).name()
    }

    pub fn from_name(name: &str) -> Option<Self> {
        shorthand_registry().lookup_id(name)
    }

    pub fn longhands(self) -> &'static [PropertyId] {
        shorthand_registry().get(self).longhands()
    }
}

/// One supported shorthand registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShorthandRegistration {
    id: ShorthandId,
    name: &'static str,
    longhands: &'static [PropertyId],
}

impl ShorthandRegistration {
    pub const fn new(
        id: ShorthandId,
        name: &'static str,
        longhands: &'static [PropertyId],
    ) -> Self {
        Self {
            id,
            name,
            longhands,
        }
    }

    pub fn id(&self) -> ShorthandId {
        self.id
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn longhands(&self) -> &'static [PropertyId] {
        self.longhands
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShorthandNameLookupEntry {
    name: &'static str,
    id: ShorthandId,
}

impl ShorthandNameLookupEntry {
    const fn new(name: &'static str, id: ShorthandId) -> Self {
        Self { name, id }
    }
}

/// Deterministic registry for Borrowser's supported shorthand subset.
///
/// Entries are intentionally narrow. Unsupported shorthand names remain
/// unsupported properties until an issue defines their grammar, expansion
/// order, tests, and docs.
#[derive(Clone, Copy, Debug)]
pub struct ShorthandRegistry {
    entries: &'static [ShorthandRegistration],
    lookup_by_name: &'static [ShorthandNameLookupEntry],
}

impl ShorthandRegistry {
    const fn new(
        entries: &'static [ShorthandRegistration],
        lookup_by_name: &'static [ShorthandNameLookupEntry],
    ) -> Self {
        Self {
            entries,
            lookup_by_name,
        }
    }

    pub fn entries(&self) -> &'static [ShorthandRegistration] {
        self.entries
    }

    pub fn get(&self, id: ShorthandId) -> &'static ShorthandRegistration {
        let registration = &self.entries[id.as_index()];
        debug_assert_eq!(
            registration.id(),
            id,
            "shorthand registry entry order must align with ShorthandId::as_index()"
        );
        registration
    }

    pub fn lookup(&self, name: &str) -> Option<&'static ShorthandRegistration> {
        let lookup_index = self
            .lookup_by_name
            .binary_search_by_key(&name, |entry| entry.name)
            .ok()?;

        Some(self.get(self.lookup_by_name[lookup_index].id))
    }

    pub fn lookup_id(&self, name: &str) -> Option<ShorthandId> {
        self.lookup(name).map(|entry| entry.id())
    }
}

pub fn shorthand_registry() -> &'static ShorthandRegistry {
    &SHORTHAND_REGISTRY
}

/// Deterministic debug snapshot for supported shorthand registrations.
///
/// This reports only implemented shorthand support. Unsupported shorthands
/// remain absent until their grammar and expansion behavior are implemented.
pub fn shorthand_registry_debug_snapshot() -> String {
    let registry = shorthand_registry();
    let mut output = String::from("version: 1\nshorthand-registry\n");
    writeln!(&mut output, "shorthands: {}", registry.entries().len()).expect("write snapshot");

    for (index, shorthand) in registry.entries().iter().enumerate() {
        writeln!(&mut output, "shorthand[{index}]: {}", shorthand.name()).expect("write snapshot");
        writeln!(&mut output, "  longhands: {}", shorthand.longhands().len())
            .expect("write snapshot");
        for (longhand_index, longhand) in shorthand.longhands().iter().enumerate() {
            writeln!(
                &mut output,
                "  longhand[{longhand_index}]: {}",
                longhand.name()
            )
            .expect("write snapshot");
        }
    }

    output
}

const OUTLINE_LONGHANDS: [PropertyId; 3] = [
    PropertyId::OutlineColor,
    PropertyId::OutlineStyle,
    PropertyId::OutlineWidth,
];

const INSET_LONGHANDS: [PropertyId; 4] = [
    PropertyId::Top,
    PropertyId::Right,
    PropertyId::Bottom,
    PropertyId::Left,
];

const SHORTHAND_REGISTRATION_DATA: [ShorthandRegistration; ShorthandId::ALL.len()] = [
    ShorthandRegistration::new(ShorthandId::Outline, "outline", &OUTLINE_LONGHANDS),
    ShorthandRegistration::new(ShorthandId::Inset, "inset", &INSET_LONGHANDS),
    ShorthandRegistration::new(
        ShorthandId::PageBreakAfter,
        "page-break-after",
        &[PropertyId::BreakAfter],
    ),
    ShorthandRegistration::new(
        ShorthandId::PageBreakBefore,
        "page-break-before",
        &[PropertyId::BreakBefore],
    ),
    ShorthandRegistration::new(
        ShorthandId::PageBreakInside,
        "page-break-inside",
        &[PropertyId::BreakInside],
    ),
    ShorthandRegistration::new(
        ShorthandId::FlexFlow,
        "flex-flow",
        &[PropertyId::FlexDirection, PropertyId::FlexWrap],
    ),
    ShorthandRegistration::new(
        ShorthandId::Flex,
        "flex",
        &[
            PropertyId::FlexGrow,
            PropertyId::FlexShrink,
            PropertyId::FlexBasis,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::Gap,
        "gap",
        &[PropertyId::RowGap, PropertyId::ColumnGap],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridGap,
        "grid-gap",
        &[PropertyId::RowGap, PropertyId::ColumnGap],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridRowGap,
        "grid-row-gap",
        &[PropertyId::RowGap],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridColumnGap,
        "grid-column-gap",
        &[PropertyId::ColumnGap],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridRow,
        "grid-row",
        &[PropertyId::GridRowStart, PropertyId::GridRowEnd],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridColumn,
        "grid-column",
        &[PropertyId::GridColumnStart, PropertyId::GridColumnEnd],
    ),
    ShorthandRegistration::new(
        ShorthandId::GridArea,
        "grid-area",
        &[
            PropertyId::GridRowStart,
            PropertyId::GridColumnStart,
            PropertyId::GridRowEnd,
            PropertyId::GridColumnEnd,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::Columns,
        "columns",
        &[PropertyId::ColumnWidth, PropertyId::ColumnCount],
    ),
    ShorthandRegistration::new(
        ShorthandId::ColumnRule,
        "column-rule",
        &[
            PropertyId::ColumnRuleWidth,
            PropertyId::ColumnRuleStyle,
            PropertyId::ColumnRuleColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::Background,
        "background",
        &[
            PropertyId::BackgroundColor,
            PropertyId::BackgroundImage,
            PropertyId::BackgroundRepeat,
            PropertyId::BackgroundPosition,
            PropertyId::BackgroundSize,
            PropertyId::BackgroundOrigin,
            PropertyId::BackgroundClip,
            PropertyId::BackgroundAttachment,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::Border,
        "border",
        &[
            PropertyId::BorderTopWidth,
            PropertyId::BorderTopStyle,
            PropertyId::BorderTopColor,
            PropertyId::BorderRightWidth,
            PropertyId::BorderRightStyle,
            PropertyId::BorderRightColor,
            PropertyId::BorderBottomWidth,
            PropertyId::BorderBottomStyle,
            PropertyId::BorderBottomColor,
            PropertyId::BorderLeftWidth,
            PropertyId::BorderLeftStyle,
            PropertyId::BorderLeftColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderBottom,
        "border-bottom",
        &[
            PropertyId::BorderBottomWidth,
            PropertyId::BorderBottomStyle,
            PropertyId::BorderBottomColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderLeft,
        "border-left",
        &[
            PropertyId::BorderLeftWidth,
            PropertyId::BorderLeftStyle,
            PropertyId::BorderLeftColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderRight,
        "border-right",
        &[
            PropertyId::BorderRightWidth,
            PropertyId::BorderRightStyle,
            PropertyId::BorderRightColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderTop,
        "border-top",
        &[
            PropertyId::BorderTopWidth,
            PropertyId::BorderTopStyle,
            PropertyId::BorderTopColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderColor,
        "border-color",
        &[
            PropertyId::BorderTopColor,
            PropertyId::BorderRightColor,
            PropertyId::BorderBottomColor,
            PropertyId::BorderLeftColor,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderStyle,
        "border-style",
        &[
            PropertyId::BorderTopStyle,
            PropertyId::BorderRightStyle,
            PropertyId::BorderBottomStyle,
            PropertyId::BorderLeftStyle,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderWidth,
        "border-width",
        &[
            PropertyId::BorderTopWidth,
            PropertyId::BorderRightWidth,
            PropertyId::BorderBottomWidth,
            PropertyId::BorderLeftWidth,
        ],
    ),
    ShorthandRegistration::new(
        ShorthandId::BorderRadius,
        "border-radius",
        &[
            PropertyId::BorderTopLeftRadius,
            PropertyId::BorderTopRightRadius,
            PropertyId::BorderBottomRightRadius,
            PropertyId::BorderBottomLeftRadius,
        ],
    ),
];

const SHORTHAND_LOOKUP_BY_NAME: [ShorthandNameLookupEntry; ShorthandId::ALL.len()] = [
    ShorthandNameLookupEntry::new("background", ShorthandId::Background),
    ShorthandNameLookupEntry::new("border", ShorthandId::Border),
    ShorthandNameLookupEntry::new("border-bottom", ShorthandId::BorderBottom),
    ShorthandNameLookupEntry::new("border-color", ShorthandId::BorderColor),
    ShorthandNameLookupEntry::new("border-left", ShorthandId::BorderLeft),
    ShorthandNameLookupEntry::new("border-radius", ShorthandId::BorderRadius),
    ShorthandNameLookupEntry::new("border-right", ShorthandId::BorderRight),
    ShorthandNameLookupEntry::new("border-style", ShorthandId::BorderStyle),
    ShorthandNameLookupEntry::new("border-top", ShorthandId::BorderTop),
    ShorthandNameLookupEntry::new("border-width", ShorthandId::BorderWidth),
    ShorthandNameLookupEntry::new("column-rule", ShorthandId::ColumnRule),
    ShorthandNameLookupEntry::new("columns", ShorthandId::Columns),
    ShorthandNameLookupEntry::new("flex", ShorthandId::Flex),
    ShorthandNameLookupEntry::new("flex-flow", ShorthandId::FlexFlow),
    ShorthandNameLookupEntry::new("gap", ShorthandId::Gap),
    ShorthandNameLookupEntry::new("grid-area", ShorthandId::GridArea),
    ShorthandNameLookupEntry::new("grid-column", ShorthandId::GridColumn),
    ShorthandNameLookupEntry::new("grid-column-gap", ShorthandId::GridColumnGap),
    ShorthandNameLookupEntry::new("grid-gap", ShorthandId::GridGap),
    ShorthandNameLookupEntry::new("grid-row", ShorthandId::GridRow),
    ShorthandNameLookupEntry::new("grid-row-gap", ShorthandId::GridRowGap),
    ShorthandNameLookupEntry::new("inset", ShorthandId::Inset),
    ShorthandNameLookupEntry::new("outline", ShorthandId::Outline),
    ShorthandNameLookupEntry::new("page-break-after", ShorthandId::PageBreakAfter),
    ShorthandNameLookupEntry::new("page-break-before", ShorthandId::PageBreakBefore),
    ShorthandNameLookupEntry::new("page-break-inside", ShorthandId::PageBreakInside),
];

static SHORTHAND_REGISTRY: ShorthandRegistry =
    ShorthandRegistry::new(&SHORTHAND_REGISTRATION_DATA, &SHORTHAND_LOOKUP_BY_NAME);
