//! Effective target facts owned by Browser. See the AQ2 rendering contract.
use std::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentUpdateError {
    InvalidDimension,
    InvalidDevicePixelRatio,
    GenerationExhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Portrait,
    Landscape,
}

impl Orientation {
    fn label(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CssViewportSize {
    width: f32,
    height: f32,
}

// Only finite dimensions with a canonical zero can be constructed.
impl Eq for CssViewportSize {}

impl CssViewportSize {
    pub fn new(width: f32, height: f32) -> Result<Self, EnvironmentUpdateError> {
        if !width.is_finite() || !height.is_finite() || width < 0.0 || height < 0.0 {
            return Err(EnvironmentUpdateError::InvalidDimension);
        }
        Ok(Self {
            width: width.abs(),
            height: height.abs(),
        })
    }

    pub fn width(self) -> f32 {
        self.width
    }

    pub fn height(self) -> f32 {
        self.height
    }

    pub fn orientation(self) -> Orientation {
        if self.height >= self.width {
            Orientation::Portrait
        } else {
            Orientation::Landscape
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DevicePixelRatio(f32);

// The private value is always finite and strictly positive.
impl Eq for DevicePixelRatio {}

impl DevicePixelRatio {
    pub fn new(value: f32) -> Result<Self, EnvironmentUpdateError> {
        if !value.is_finite() || value <= 0.0 {
            return Err(EnvironmentUpdateError::InvalidDevicePixelRatio);
        }
        Ok(Self(value))
    }

    pub fn value(self) -> f32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderingTarget {
    Screen,
    Print { page_box: Option<CssViewportSize> },
}

impl RenderingTarget {
    fn page_box(self) -> Option<CssViewportSize> {
        match self {
            Self::Screen => None,
            Self::Print { page_box } => page_box,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderingEnvironment {
    pub viewport: CssViewportSize,
    pub dpr: DevicePixelRatio,
    pub target: RenderingTarget,
    /// Minimum bits per color component. Zero means non-color.
    pub color_bits: Option<u16>,
}

impl RenderingEnvironment {
    pub(crate) fn media_environment(self) -> css::MediaEnvironment {
        let target = match self.target {
            RenderingTarget::Screen => css::MediaTarget::Screen,
            RenderingTarget::Print { .. } => css::MediaTarget::Print,
        };
        css::MediaEnvironment::new(
            target,
            self.media_size().map(|size| (size.width(), size.height())),
            self.resolution_dppx(),
            self.color_bits,
        )
        .expect("AQ2 dimensions and pixel ratio are validated at construction")
    }

    pub fn media_size(self) -> Option<CssViewportSize> {
        match self.target {
            RenderingTarget::Screen => Some(self.viewport),
            RenderingTarget::Print { page_box } => page_box,
        }
    }

    pub fn resolution_dppx(self) -> Option<f32> {
        match self.target {
            RenderingTarget::Screen => Some(self.dpr.value()),
            RenderingTarget::Print { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnvironmentGeneration(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnvironmentChange {
    Initial,
    Width,
    Height,
    Dpr,
    Medium,
    PageBox,
    Color,
    ViewportOrientation,
    MediaOrientation,
    Atlas,
}

impl EnvironmentChange {
    const ALL: [(Self, &'static str); 10] = [
        (Self::Initial, "initial"),
        (Self::Width, "width"),
        (Self::Height, "height"),
        (Self::Dpr, "dpr"),
        (Self::Medium, "medium"),
        (Self::PageBox, "page-box"),
        (Self::Color, "color"),
        (Self::ViewportOrientation, "viewport-orientation"),
        (Self::MediaOrientation, "media-orientation"),
        (Self::Atlas, "atlas"),
    ];

    const fn mask(self) -> u16 {
        1 << (self as u16)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EnvironmentChanges(u16);

impl EnvironmentChanges {
    pub(crate) fn insert(&mut self, change: EnvironmentChange) {
        self.0 |= change.mask();
    }

    pub(crate) fn contains(self, change: EnvironmentChange) -> bool {
        self.0 & change.mask() != 0
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub(crate) fn write_labels(self, out: &mut String) -> fmt::Result {
        for (change, label) in EnvironmentChange::ALL {
            if self.contains(change) {
                write!(out, " {label}")?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EnvironmentWork {
    pub(crate) pending: EnvironmentChanges,
    pub(crate) updated: bool,
    pub(crate) style_requested: bool,
}

impl EnvironmentWork {
    pub(crate) fn write_snapshot(self, out: &mut String) -> fmt::Result {
        let status = if self.updated {
            "changed"
        } else if self.pending.is_empty() {
            "no-op"
        } else {
            "retry"
        };
        write!(out, "environment-work: update={status} pending:")?;
        if self.pending.is_empty() {
            write!(out, " none")?;
        }
        self.pending.write_labels(out)?;
        writeln!(out, " style-requested={}", self.style_requested)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RetainedEnvironment {
    pub(crate) generation: EnvironmentGeneration,
    pub(crate) facts: RenderingEnvironment,
    pub(crate) changes: EnvironmentChanges,
}

impl RetainedEnvironment {
    pub(crate) fn transition(
        previous: Option<Self>,
        facts: RenderingEnvironment,
    ) -> Result<Option<Self>, EnvironmentUpdateError> {
        use EnvironmentChange::*;

        let mut changes = EnvironmentChanges::default();
        let generation = if let Some(old) = previous {
            let before = old.facts;
            if before == facts {
                return Ok(None);
            }
            for (change, changed) in [
                (Width, before.viewport.width != facts.viewport.width),
                (Height, before.viewport.height != facts.viewport.height),
                (Dpr, before.dpr != facts.dpr),
                (
                    Medium,
                    std::mem::discriminant(&before.target) != std::mem::discriminant(&facts.target),
                ),
                (PageBox, before.target.page_box() != facts.target.page_box()),
                (Color, before.color_bits != facts.color_bits),
                (
                    ViewportOrientation,
                    before.viewport.orientation() != facts.viewport.orientation(),
                ),
                (
                    MediaOrientation,
                    before.media_size().map(CssViewportSize::orientation)
                        != facts.media_size().map(CssViewportSize::orientation),
                ),
            ] {
                if changed {
                    changes.insert(change);
                }
            }
            old.generation
                .0
                .checked_add(1)
                .ok_or(EnvironmentUpdateError::GenerationExhausted)?
        } else {
            changes.insert(Initial);
            1
        };
        Ok(Some(Self {
            generation: EnvironmentGeneration(generation),
            facts,
            changes,
        }))
    }

    pub(crate) fn write_snapshot(self, out: &mut String) -> fmt::Result {
        let facts = self.facts;
        let size = facts.viewport;
        let (medium, basis) = match facts.target {
            RenderingTarget::Screen => ("screen", "viewport"),
            RenderingTarget::Print { .. } => ("print", "page-box"),
        };
        writeln!(out, "environment: generation={}", self.generation.0)?;
        writeln!(
            out,
            "  viewport: continuous-css-px {}x{} orientation={}",
            size.width,
            size.height,
            size.orientation().label()
        )?;
        writeln!(out, "  dpr: {}", facts.dpr.value())?;
        writeln!(
            out,
            "  medium: {medium} basis={basis} orientation={}",
            facts
                .media_size()
                .map_or("unavailable", |s| s.orientation().label())
        )?;
        match facts.target.page_box() {
            Some(page) => writeln!(out, "  page-box-css-px: {}x{}", page.width, page.height)?,
            None => writeln!(out, "  page-box-css-px: unavailable")?,
        }
        match facts.resolution_dppx() {
            Some(value) => writeln!(out, "  resolution-dppx: {value}")?,
            None => writeln!(out, "  resolution-dppx: unavailable")?,
        }
        match facts.color_bits {
            Some(value) => writeln!(out, "  color-bits: {value}")?,
            None => writeln!(out, "  color-bits: unavailable")?,
        }
        write!(out, "  changed:")?;
        self.changes.write_labels(out)?;
        writeln!(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aq2_validates_effective_facts_and_degenerate_axes() {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
            for size in [
                CssViewportSize::new(invalid, 0.0),
                CssViewportSize::new(1.0, invalid),
            ] {
                assert_eq!(size, Err(EnvironmentUpdateError::InvalidDimension));
            }
            assert_eq!(
                DevicePixelRatio::new(invalid),
                Err(EnvironmentUpdateError::InvalidDevicePixelRatio)
            );
        }
        for zero in [0.0, -0.0] {
            assert_eq!(
                DevicePixelRatio::new(zero),
                Err(EnvironmentUpdateError::InvalidDevicePixelRatio)
            );
            let size = CssViewportSize::new(zero, zero).unwrap();
            assert_eq!(size.width().to_bits(), 0);
            assert_eq!(size.height().to_bits(), 0);
            assert_eq!(size.orientation(), Orientation::Portrait);
        }
        for (width, height, orientation) in [
            (0.0, 1.0, Orientation::Portrait),
            (1.0, 0.0, Orientation::Landscape),
            (640.0, 640.0, Orientation::Portrait),
            (640.0_f32.next_up(), 640.0, Orientation::Landscape),
        ] {
            assert_eq!(
                CssViewportSize::new(width, height).unwrap().orientation(),
                orientation
            );
        }
    }

    #[test]
    fn aq2_precise_transitions_and_stable_snapshots() {
        let mut facts = RenderingEnvironment {
            viewport: CssViewportSize::new(639.9, -0.0).unwrap(),
            dpr: DevicePixelRatio::new(1.25).unwrap(),
            target: RenderingTarget::Screen,
            color_bits: None,
        };
        let initial = RetainedEnvironment::transition(None, facts)
            .unwrap()
            .unwrap();
        let snapshot = |state: RetainedEnvironment| {
            let mut out = String::new();
            state.write_snapshot(&mut out).unwrap();
            out
        };
        assert_eq!(
            snapshot(initial),
            concat!(
                "environment: generation=1\n",
                "  viewport: continuous-css-px 639.9x0 orientation=landscape\n",
                "  dpr: 1.25\n",
                "  medium: screen basis=viewport orientation=landscape\n",
                "  page-box-css-px: unavailable\n",
                "  resolution-dppx: 1.25\n",
                "  color-bits: unavailable\n",
                "  changed: initial\n",
            )
        );
        facts.viewport = CssViewportSize::new(639.9, 0.0).unwrap();
        assert_eq!(
            RetainedEnvironment::transition(Some(initial), facts),
            Ok(None)
        );
        facts.viewport = CssViewportSize::new(640.1, 0.0).unwrap();
        let wider = RetainedEnvironment::transition(Some(initial), facts)
            .unwrap()
            .unwrap();
        assert!(snapshot(wider).ends_with("  changed: width\n"));
        facts.viewport = CssViewportSize::new(640.1_f32.next_up(), 0.0).unwrap();
        let adjacent = RetainedEnvironment::transition(Some(wider), facts)
            .unwrap()
            .unwrap();
        assert_eq!(adjacent.generation.0, 3);
        facts.target = RenderingTarget::Print { page_box: None };
        assert_eq!(facts.media_size(), None);
        assert_eq!(facts.resolution_dppx(), None);
        facts.viewport = CssViewportSize::new(800.0, 0.0).unwrap();
        facts.target = RenderingTarget::Print {
            page_box: Some(CssViewportSize::new(600.0, 800.0).unwrap()),
        };
        facts.color_bits = Some(0);
        let print = RetainedEnvironment::transition(Some(wider), facts)
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot(print),
            concat!(
                "environment: generation=3\n",
                "  viewport: continuous-css-px 800x0 orientation=landscape\n",
                "  dpr: 1.25\n",
                "  medium: print basis=page-box orientation=portrait\n",
                "  page-box-css-px: 600x800\n",
                "  resolution-dppx: unavailable\n",
                "  color-bits: 0\n",
                "  changed: width medium page-box color media-orientation\n",
            )
        );
    }
}
