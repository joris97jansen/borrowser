//! Margin-box exclusions in one block formatting context.

use std::{fmt, sync::Arc};

use css::Clear;

use crate::{FloatSide, LayoutBox, Rectangle, SignedCssPx};

/// Which vertical float boundary a box requested, and whether it needed to
/// break adjoining margins or constrain the placement of another float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Clearance {
    NotNeeded,
    Applied(SignedCssPx),
}

pub(crate) fn matches_clear(clear: Clear, side: FloatSide) -> bool {
    matches!(
        (clear, side),
        (Clear::Both, _) | (Clear::Left, FloatSide::Left) | (Clear::Right, FloatSide::Right)
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FloatArea {
    pub(crate) side: FloatSide,
    pub(crate) inline: [f64; 2],
    pub(crate) block: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AvailableBand {
    pub(crate) inline: [f64; 2],
    pub(crate) next_bottom: Option<f64>,
}

impl AvailableBand {
    pub(crate) fn width(self) -> f64 {
        (self.inline[1] - self.inline[0]).max(0.0)
    }
}

/// A snapshot of the floats that precede one inline formatting host. Keep
/// their original coordinates and project into the host's local space on use.
#[derive(Clone, Copy, Default)]
pub(crate) struct FloatExclusions<'a> {
    areas: &'a [FloatArea],
    origin: [f64; 2],
}

impl FloatExclusions<'_> {
    pub(crate) fn is_empty(self) -> bool {
        self.areas.is_empty()
    }

    /// Intersect a candidate's full vertical span with earlier float boxes.
    pub(crate) fn available_band(self, bounds: [f64; 2], [top, bottom]: [f64; 2]) -> AvailableBand {
        let mut band = AvailableBand {
            inline: bounds,
            next_bottom: None,
        };
        let [x, y] = self.origin;
        for area in self.areas {
            let [left, right] = area.inline.map(|edge| edge - x);
            let [start, end] = area.block.map(|edge| edge - y);
            if start >= end
                || left >= right
                || end <= top
                || start > top && start >= bottom
                || right <= bounds[0]
                || left >= bounds[1]
            {
                continue;
            }
            match area.side {
                FloatSide::Left => band.inline[0] = band.inline[0].max(right.min(bounds[1])),
                FloatSide::Right => band.inline[1] = band.inline[1].min(left.max(bounds[0])),
            }
            band.next_bottom = Some(band.next_bottom.map_or(end, |previous| previous.min(end)));
        }
        band
    }

    pub(crate) fn for_replay(self) -> Option<Box<InlineFloatAreas>> {
        (!self.is_empty()).then(|| {
            Box::new(InlineFloatAreas {
                list: None,
                count: self.areas.len(),
                origin: self.origin,
            })
        })
    }
}

/// Inline boxes record only an origin and the length of the source-order
/// prefix they measured. The completed context supplies one shared list.
#[derive(Clone)]
pub(crate) struct InlineFloatAreas {
    list: Option<Arc<[FloatArea]>>,
    count: usize,
    origin: [f64; 2],
}

impl fmt::Debug for InlineFloatAreas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InlineFloatAreas")
            .field("count", &self.count)
            .field("origin", &self.origin)
            .finish()
    }
}

impl InlineFloatAreas {
    pub(crate) fn exclusions(&self) -> FloatExclusions<'_> {
        let list = self.list.as_ref().expect("completed formatting context");
        FloatExclusions {
            areas: &list[..self.count],
            origin: self.origin,
        }
    }

    #[cfg(test)]
    pub(crate) fn shares_storage_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(self.list.as_ref().unwrap(), other.list.as_ref().unwrap())
    }
}

#[derive(Default)]
pub(crate) struct FloatContext {
    areas: Vec<FloatArea>,
    left_bottom: Option<f64>,
    right_bottom: Option<f64>,
}

pub(crate) struct FloatFit {
    pub(crate) top: f64,
    pub(crate) band: AvailableBand,
    pub(crate) avoided: bool,
}

impl FloatContext {
    pub(crate) fn latest_top(&self) -> Option<f64> {
        self.areas.last().map(|area| area.block[0])
    }

    pub(crate) fn max_bottom(&self) -> Option<f64> {
        self.clear_bottom(Clear::Both)
    }

    pub(crate) fn clear_bottom(&self, clear: Clear) -> Option<f64> {
        match clear {
            Clear::None => None,
            Clear::Left => self.left_bottom,
            Clear::Right => self.right_bottom,
            Clear::Both => self
                .left_bottom
                .into_iter()
                .chain(self.right_bottom)
                .reduce(f64::max),
        }
    }

    pub(crate) fn push(&mut self, area: FloatArea) {
        let bottom = match area.side {
            FloatSide::Left => &mut self.left_bottom,
            FloatSide::Right => &mut self.right_bottom,
        };
        *bottom = Some(bottom.map_or(area.block[1], |old| old.max(area.block[1])));
        self.areas.push(area);
    }

    pub(crate) fn fit(
        &self,
        bounds: [f64; 2],
        mut top: f64,
        [width, height]: [f64; 2],
        side: FloatSide,
    ) -> FloatFit {
        let exclusions = FloatExclusions {
            areas: &self.areas,
            origin: [0.0; 2],
        };
        // An oversized box stays anchored to its side. Include the overflow
        // in collision tests even when an earlier float sits outside bounds.
        let oversized = width > bounds[1] - bounds[0];
        let search = if oversized {
            match side {
                FloatSide::Left => [bounds[0], bounds[0] + width],
                FloatSide::Right => [bounds[1] - width, bounds[1]],
            }
        } else {
            bounds
        };
        let mut avoided = false;
        loop {
            let mut band = exclusions.available_band(search, [top, top + height]);
            if let Some(bottom) = band.next_bottom {
                avoided = true;
                if oversized || width > band.width() {
                    top = bottom;
                    continue;
                }
            }
            if oversized {
                band.inline = bounds;
            }
            return FloatFit { top, band, avoided };
        }
    }

    pub(crate) fn exclusions_for_inline(&self, rect: Rectangle) -> FloatExclusions<'_> {
        let [x, y, width] = [rect.x, rect.y, rect.width].map(f64::from);
        if self
            .areas
            .iter()
            .any(|area| area.inline[0] < x + width && area.inline[1] > x && area.block[1] > y)
        {
            FloatExclusions {
                areas: &self.areas,
                origin: [x, y],
            }
        } else {
            FloatExclusions::default()
        }
    }

    pub(crate) fn finish(self, root: &mut LayoutBox<'_, '_>) {
        if !self.areas.is_empty() {
            attach_list(root, &self.areas.into());
        }
    }
}

fn attach_list(node: &mut LayoutBox<'_, '_>, list: &Arc<[FloatArea]>) {
    if let Some(areas) = &mut node.line_floats {
        areas.list = Some(Arc::clone(list));
    }
    for child in &mut node.children {
        if !child.establishes_float_context()
            && child.flow_participation().out_of_flow_kind().is_none()
        {
            attach_list(child, list);
        }
    }
}

pub(crate) fn coordinate(value: f64) -> f32 {
    SignedCssPx::saturating(value as f32).get()
}
