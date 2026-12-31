use std::fmt;
use std::sync::Arc;

use super::{Length, LengthPercentage};

macro_rules! keywords {
    ($name:ident { $($variant:ident => $keyword:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub(crate) fn from_keyword(keyword: &str) -> Option<Self> {
                match keyword {
                    $($keyword => Some(Self::$variant),)+
                    _ => None,
                }
            }

            pub(crate) const fn keyword(self) -> &'static str {
                match self { $(Self::$variant => $keyword,)+ }
            }
        }
    };
}

keywords!(FlexDirection {
    Row => "row", RowReverse => "row-reverse", Column => "column", ColumnReverse => "column-reverse",
});
keywords!(FlexWrap { NoWrap => "nowrap", Wrap => "wrap", WrapReverse => "wrap-reverse" });
keywords!(AlignmentPosition {
    Start => "start", End => "end", Center => "center",
    FlexStart => "flex-start", FlexEnd => "flex-end", SelfStart => "self-start",
    SelfEnd => "self-end", Left => "left", Right => "right",
});
keywords!(OverflowAlignment { Safe => "safe", Unsafe => "unsafe" });
keywords!(AlignmentDistribution {
    Stretch => "stretch", SpaceBetween => "space-between", SpaceAround => "space-around",
    SpaceEvenly => "space-evenly",
});
keywords!(TableLayout { Auto => "auto", Fixed => "fixed" });
keywords!(BorderCollapse { Separate => "separate", Collapse => "collapse" });
keywords!(CaptionSide { Top => "top", Bottom => "bottom" });
keywords!(EmptyCells { Show => "show", Hide => "hide" });
keywords!(ColumnFill { Auto => "auto", Balance => "balance", BalanceAll => "balance-all" });
keywords!(ColumnRuleStyle {
    None => "none", Hidden => "hidden", Dotted => "dotted", Dashed => "dashed", Solid => "solid",
    Double => "double", Groove => "groove", Ridge => "ridge", Inset => "inset", Outset => "outset",
});
keywords!(LineWidth {
    Thin => "thin", Medium => "medium", Thick => "thick",
});
keywords!(IntrinsicSizeKeyword {
    MinContent => "min-content", MaxContent => "max-content", FitContent => "fit-content",
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaselineAlignment {
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemAlignment {
    Auto,
    Normal,
    Stretch,
    Baseline(BaselineAlignment),
    Position(Option<OverflowAlignment>, AlignmentPosition),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentAlignment {
    Normal,
    Baseline(BaselineAlignment),
    Distribution(AlignmentDistribution),
    Position(Option<OverflowAlignment>, AlignmentPosition),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlexBasis<P> {
    Auto,
    Content,
    Intrinsic(IntrinsicSizeKeyword),
    LengthPercentage(P),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridTrackBreadth<P> {
    Auto,
    MinContent,
    MaxContent,
    LengthPercentage(P),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridTrackMaximum<P, N> {
    Breadth(GridTrackBreadth<P>),
    Fraction(N),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridTrack<P, N> {
    Breadth(GridTrackMaximum<P, N>),
    MinMax(GridTrackBreadth<P>, GridTrackMaximum<P, N>),
    FitContent(P),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridTrackListItem<P, N> {
    Track(GridTrack<P, N>),
    Repeat {
        count: usize,
        tracks: Arc<[GridTrack<P, N>]>,
    },
}

impl<P, N> GridTrackListItem<P, N> {
    /// One copy of the track pattern. Layout uses the repeat count when placing tracks.
    pub fn pattern(&self) -> &[GridTrack<P, N>] {
        match self {
            Self::Track(track) => std::slice::from_ref(track),
            Self::Repeat { tracks, .. } => tracks,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridTracks<P, N> {
    None,
    List(Arc<[GridTrackListItem<P, N>]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridAxis {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridAutoFlow {
    pub axis: GridAxis,
    pub dense: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GridLine {
    Auto,
    Named(Arc<str>),
    Line { index: i32, name: Option<Arc<str>> },
    Span { count: u32, name: Option<Arc<str>> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridArea {
    pub name: Arc<str>,
    /// Zero-based row and column, with exclusive ends.
    pub rows: std::ops::Range<usize>,
    pub columns: std::ops::Range<usize>,
}

pub(crate) const MAX_GRID_AREA_CELLS: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridAreas {
    rows: usize,
    columns: usize,
    areas: Arc<[GridArea]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleColor<C> {
    CurrentColor,
    Color(C),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleWidth<L> {
    Keyword(LineWidth),
    Length(L),
}

/// The shared shape of specified and computed advanced layout values.
/// CSS normalizes length, percentage, number and color payloads at the computed boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdvancedLayoutValue<L, P, N, C, W> {
    FlexDirection(FlexDirection),
    FlexWrap(FlexWrap),
    FlexFactor(N),
    FlexBasis(FlexBasis<P>),
    ItemAlignment(ItemAlignment),
    ContentAlignment(ContentAlignment),
    Gap(Option<P>),
    Order(i32),
    GridTracks(GridTracks<P, N>),
    GridAreas(Option<GridAreas>),
    GridAutoFlow(GridAutoFlow),
    GridLine(GridLine),
    TableLayout(TableLayout),
    BorderCollapse(BorderCollapse),
    BorderSpacing([L; 2]),
    CaptionSide(CaptionSide),
    EmptyCells(EmptyCells),
    ColumnCount(Option<u32>),
    ColumnWidth(Option<L>),
    ColumnFill(ColumnFill),
    ColumnRuleWidth(W),
    ColumnRuleStyle(ColumnRuleStyle),
    ColumnRuleColor(RuleColor<C>),
}

pub type ComputedAdvancedLayoutValue =
    AdvancedLayoutValue<Length, LengthPercentage, f32, (u8, u8, u8, u8), Length>;

macro_rules! value_kinds {
    ($($kind:ident => $label:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum AdvancedLayoutValueKind { $($kind),+ }

        impl AdvancedLayoutValueKind {
            pub(crate) fn as_debug_label(self) -> &'static str {
                match self { $(Self::$kind => $label,)+ }
            }
        }

        impl<L, P, N, C, W> AdvancedLayoutValue<L, P, N, C, W> {
            pub(crate) fn kind(&self) -> AdvancedLayoutValueKind {
                match self { $(Self::$kind(_) => AdvancedLayoutValueKind::$kind,)+ }
            }
        }
    };
}

value_kinds! {
    FlexDirection => "flex-direction",
    FlexWrap => "flex-wrap",
    FlexFactor => "flex-factor",
    FlexBasis => "flex-basis",
    ItemAlignment => "item-alignment",
    ContentAlignment => "content-alignment",
    Gap => "gap-size",
    Order => "order-integer",
    GridTracks => "grid-tracks",
    GridAreas => "grid-areas",
    GridAutoFlow => "grid-auto-flow",
    GridLine => "grid-line",
    TableLayout => "table-layout",
    BorderCollapse => "border-collapse",
    BorderSpacing => "border-spacing",
    CaptionSide => "caption-side",
    EmptyCells => "empty-cells",
    ColumnCount => "column-count",
    ColumnWidth => "column-width",
    ColumnFill => "column-fill",
    ColumnRuleWidth => "column-rule-width",
    ColumnRuleStyle => "column-rule-style",
    ColumnRuleColor => "column-rule-color",
}

/// Registry defaults before computed-value normalization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvancedLayoutInitial {
    Row,
    NoWrap,
    GrowZero,
    ShrinkOne,
    AutoBasis,
    NormalItems,
    AutoSelf,
    NormalContent,
    NormalGap,
    OrderZero,
    NoTracks,
    AutoTracks,
    NoAreas,
    RowAutoFlow,
    AutoLine,
    AutoTable,
    SeparateBorders,
    ZeroSpacing,
    TopCaption,
    ShowEmptyCells,
    AutoCount,
    AutoWidth,
    Balance,
    MediumRule,
    NoRule,
    CurrentColor,
}

impl AdvancedLayoutInitial {
    pub(crate) fn keyword(self) -> &'static str {
        match self {
            Self::Row | Self::RowAutoFlow => "row",
            Self::NoWrap => "nowrap",
            Self::GrowZero | Self::OrderZero => "0",
            Self::ShrinkOne => "1",
            Self::AutoBasis
            | Self::AutoSelf
            | Self::AutoTracks
            | Self::AutoLine
            | Self::AutoTable
            | Self::AutoCount
            | Self::AutoWidth => "auto",
            Self::NormalItems | Self::NormalContent | Self::NormalGap => "normal",
            Self::NoTracks | Self::NoAreas | Self::NoRule => "none",
            Self::SeparateBorders => "separate",
            Self::ZeroSpacing => "0px",
            Self::TopCaption => "top",
            Self::ShowEmptyCells => "show",
            Self::Balance => "balance",
            Self::MediumRule => "medium",
            Self::CurrentColor => "currentcolor",
        }
    }
}

impl LineWidth {
    pub(crate) fn computed(self) -> Length {
        Length::Px(match self {
            Self::Thin => 1.0,
            Self::Medium => 3.0,
            Self::Thick => 5.0,
        })
    }
}

impl From<AdvancedLayoutInitial> for ComputedAdvancedLayoutValue {
    fn from(initial: AdvancedLayoutInitial) -> Self {
        use AdvancedLayoutInitial as Initial;
        match initial {
            Initial::Row => Self::FlexDirection(FlexDirection::Row),
            Initial::NoWrap => Self::FlexWrap(FlexWrap::NoWrap),
            Initial::GrowZero => Self::FlexFactor(0.0),
            Initial::ShrinkOne => Self::FlexFactor(1.0),
            Initial::AutoBasis => Self::FlexBasis(FlexBasis::Auto),
            Initial::NormalItems => Self::ItemAlignment(ItemAlignment::Normal),
            Initial::AutoSelf => Self::ItemAlignment(ItemAlignment::Auto),
            Initial::NormalContent => Self::ContentAlignment(ContentAlignment::Normal),
            Initial::NormalGap => Self::Gap(None),
            Initial::OrderZero => Self::Order(0),
            Initial::NoTracks => Self::GridTracks(GridTracks::None),
            Initial::AutoTracks => {
                static AUTO_TRACKS: std::sync::LazyLock<
                    Arc<[GridTrackListItem<LengthPercentage, f32>]>,
                > = std::sync::LazyLock::new(|| {
                    Arc::new([GridTrackListItem::Track(GridTrack::Breadth(
                        GridTrackMaximum::Breadth(GridTrackBreadth::Auto),
                    ))])
                });
                Self::GridTracks(GridTracks::List(Arc::clone(&AUTO_TRACKS)))
            }
            Initial::NoAreas => Self::GridAreas(None),
            Initial::RowAutoFlow => Self::GridAutoFlow(GridAutoFlow {
                axis: GridAxis::Row,
                dense: false,
            }),
            Initial::AutoLine => Self::GridLine(GridLine::Auto),
            Initial::AutoTable => Self::TableLayout(TableLayout::Auto),
            Initial::SeparateBorders => Self::BorderCollapse(BorderCollapse::Separate),
            Initial::ZeroSpacing => Self::BorderSpacing([Length::Px(0.0); 2]),
            Initial::TopCaption => Self::CaptionSide(CaptionSide::Top),
            Initial::ShowEmptyCells => Self::EmptyCells(EmptyCells::Show),
            Initial::AutoCount => Self::ColumnCount(None),
            Initial::AutoWidth => Self::ColumnWidth(None),
            Initial::Balance => Self::ColumnFill(ColumnFill::Balance),
            Initial::MediumRule => Self::ColumnRuleWidth(LineWidth::Medium.computed()),
            Initial::NoRule => Self::ColumnRuleStyle(ColumnRuleStyle::None),
            Initial::CurrentColor => Self::ColumnRuleColor(RuleColor::CurrentColor),
        }
    }
}

impl<L, P, N, C, W> AdvancedLayoutValue<L, P, N, C, W> {
    pub(crate) fn write_css_text<Out: fmt::Write>(
        &self,
        out: &mut Out,
        length: impl Fn(&mut Out, &L) -> fmt::Result,
        percentage: impl Fn(&mut Out, &P) -> fmt::Result,
        number: impl Fn(&mut Out, &N) -> fmt::Result,
        color: impl Fn(&mut Out, &C) -> fmt::Result,
        rule_width: impl Fn(&mut Out, &W) -> fmt::Result,
    ) -> fmt::Result {
        match self {
            Self::FlexDirection(value) => out.write_str(value.keyword()),
            Self::FlexWrap(value) => out.write_str(value.keyword()),
            Self::FlexFactor(value) => number(out, value),
            Self::FlexBasis(value) => match value {
                FlexBasis::Auto => out.write_str("auto"),
                FlexBasis::Content => out.write_str("content"),
                FlexBasis::Intrinsic(value) => out.write_str(value.keyword()),
                FlexBasis::LengthPercentage(value) => percentage(out, value),
            },
            Self::ItemAlignment(value) => match value {
                ItemAlignment::Auto => out.write_str("auto"),
                ItemAlignment::Normal => out.write_str("normal"),
                ItemAlignment::Stretch => out.write_str("stretch"),
                ItemAlignment::Baseline(value) => out.write_str(baseline(*value)),
                ItemAlignment::Position(overflow, value) => write_position(out, *overflow, *value),
            },
            Self::ContentAlignment(value) => match value {
                ContentAlignment::Normal => out.write_str("normal"),
                ContentAlignment::Baseline(value) => out.write_str(baseline(*value)),
                ContentAlignment::Distribution(value) => out.write_str(value.keyword()),
                ContentAlignment::Position(overflow, value) => {
                    write_position(out, *overflow, *value)
                }
            },
            Self::Gap(value) => match value {
                Some(value) => percentage(out, value),
                None => out.write_str("normal"),
            },
            Self::Order(value) => write!(out, "{value}"),
            Self::GridTracks(GridTracks::None) | Self::GridAreas(None) => out.write_str("none"),
            Self::GridTracks(GridTracks::List(tracks)) => {
                let breadth = |out: &mut Out, value: &GridTrackBreadth<P>| match value {
                    GridTrackBreadth::Auto => out.write_str("auto"),
                    GridTrackBreadth::MinContent => out.write_str("min-content"),
                    GridTrackBreadth::MaxContent => out.write_str("max-content"),
                    GridTrackBreadth::LengthPercentage(value) => percentage(out, value),
                };
                let max = |out: &mut Out, value: &GridTrackMaximum<P, N>| match value {
                    GridTrackMaximum::Breadth(value) => breadth(out, value),
                    GridTrackMaximum::Fraction(value) => {
                        number(out, value)?;
                        out.write_str("fr")
                    }
                };
                let track = |out: &mut Out, track: &GridTrack<P, N>| match track {
                    GridTrack::Breadth(value) => max(out, value),
                    GridTrack::MinMax(min, maximum) => {
                        out.write_str("minmax(")?;
                        breadth(out, min)?;
                        out.write_str(", ")?;
                        max(out, maximum)?;
                        out.write_char(')')
                    }
                    GridTrack::FitContent(value) => {
                        out.write_str("fit-content(")?;
                        percentage(out, value)?;
                        out.write_char(')')
                    }
                };
                write_space_separated(out, tracks.iter(), |out, item| match item {
                    GridTrackListItem::Track(value) => track(out, value),
                    GridTrackListItem::Repeat { count, tracks } => {
                        write!(out, "repeat({count}, ")?;
                        write_space_separated(out, tracks.iter(), track)?;
                        out.write_char(')')
                    }
                })
            }
            Self::GridAreas(Some(areas)) => areas.write_css_text(out),
            Self::GridAutoFlow(value) => {
                out.write_str(match value.axis {
                    GridAxis::Row => "row",
                    GridAxis::Column => "column",
                })?;
                if value.dense {
                    out.write_str(" dense")?;
                }
                Ok(())
            }
            Self::GridLine(value) => write!(out, "{value}"),
            Self::TableLayout(value) => out.write_str(value.keyword()),
            Self::BorderCollapse(value) => out.write_str(value.keyword()),
            Self::BorderSpacing([horizontal, vertical]) => {
                length(out, horizontal)?;
                out.write_char(' ')?;
                length(out, vertical)
            }
            Self::CaptionSide(value) => out.write_str(value.keyword()),
            Self::EmptyCells(value) => out.write_str(value.keyword()),
            Self::ColumnCount(Some(value)) => write!(out, "{value}"),
            Self::ColumnWidth(Some(value)) => length(out, value),
            Self::ColumnCount(None) | Self::ColumnWidth(None) => out.write_str("auto"),
            Self::ColumnFill(value) => out.write_str(value.keyword()),
            Self::ColumnRuleWidth(value) => rule_width(out, value),
            Self::ColumnRuleStyle(value) => out.write_str(value.keyword()),
            Self::ColumnRuleColor(RuleColor::CurrentColor) => out.write_str("currentcolor"),
            Self::ColumnRuleColor(RuleColor::Color(value)) => color(out, value),
        }
    }
}

fn write_space_separated<Out: fmt::Write, Item>(
    out: &mut Out,
    items: impl Iterator<Item = Item>,
    write_item: impl Fn(&mut Out, Item) -> fmt::Result,
) -> fmt::Result {
    for (index, item) in items.enumerate() {
        if index != 0 {
            out.write_char(' ')?;
        }
        write_item(out, item)?;
    }
    Ok(())
}

fn baseline(value: BaselineAlignment) -> &'static str {
    match value {
        BaselineAlignment::First => "baseline",
        BaselineAlignment::Last => "last baseline",
    }
}

fn write_position(
    out: &mut impl fmt::Write,
    overflow: Option<OverflowAlignment>,
    value: AlignmentPosition,
) -> fmt::Result {
    if let Some(overflow) = overflow {
        out.write_str(overflow.keyword())?;
        out.write_char(' ')?;
    }
    out.write_str(value.keyword())
}

impl fmt::Display for GridLine {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auto => return out.write_str("auto"),
            Self::Named(name) => return write_grid_name(out, name),
            Self::Line { index, .. } => write!(out, "{index}")?,
            Self::Span { count, .. } => write!(out, "span {count}")?,
        }
        if let Self::Line {
            name: Some(name), ..
        }
        | Self::Span {
            name: Some(name), ..
        } = self
        {
            out.write_str(" ")?;
            write_grid_name(out, name)?;
        }
        Ok(())
    }
}

fn write_grid_name(out: &mut impl fmt::Write, name: &str) -> fmt::Result {
    for (index, ch) in name.chars().enumerate() {
        let digit_needs_escape =
            ch.is_ascii_digit() && (index == 0 || (index == 1 && name.starts_with('-')));
        if digit_needs_escape || ch.is_control() {
            write!(out, "\\{:x} ", u32::from(ch))?;
        } else if ch.is_alphanumeric() || !ch.is_ascii() || ch == '_' || (ch == '-' && name != "-")
        {
            out.write_char(ch)?;
        } else {
            write!(out, "\\{ch}")?;
        }
    }
    Ok(())
}

impl GridAreas {
    pub(crate) fn new(rows: usize, columns: usize, areas: Arc<[GridArea]>) -> Self {
        Self {
            rows,
            columns,
            areas,
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn areas(&self) -> &[GridArea] {
        &self.areas
    }

    fn write_css_text(&self, out: &mut impl fmt::Write) -> fmt::Result {
        // The parser bounds the matrix, so diagnostic serialization can map
        // cells to area indices without retaining heap scratch or copying names.
        let mut cells = [0u16; MAX_GRID_AREA_CELLS];
        let cells = &mut cells[..self.rows * self.columns];
        for (index, area) in self.areas.iter().enumerate() {
            let code = u16::try_from(index + 1).expect("parsed grid area count fits in u16");
            for row in area.rows.clone() {
                let offset = row * self.columns;
                cells[offset + area.columns.start..offset + area.columns.end].fill(code);
            }
        }
        write_space_separated(out, cells.chunks(self.columns), |out, row| {
            out.write_char('"')?;
            write_space_separated(out, row.iter().copied(), |out, cell| {
                let name = match cell {
                    0 => ".",
                    code => &self.areas[usize::from(code - 1)].name,
                };
                out.write_str(name)
            })?;
            out.write_char('"')
        })
    }
}
