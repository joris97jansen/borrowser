//! Copyable evidence for an individual image owner. No display entitlement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFallback {
    #[default]
    Unavailable,
    Missing,
    Unissued,
    Pending,
    Dormant,
    Failed,
    Cancelled,
    Unsupported,
    Discarded,
    ZeroDensity,
    ScaleOutOfRange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IntrinsicSize {
    Natural {
        css_px: [f64; 2],
        ratio: [u32; 2],
    },
    RatioOnly {
        ratio: [u32; 2],
        reason: ImageFallback,
    },
    Unavailable(ImageFallback),
}

impl Default for IntrinsicSize {
    fn default() -> Self {
        Self::Unavailable(ImageFallback::Unavailable)
    }
}

impl IntrinsicSize {
    pub fn raster(pixels: [u32; 2]) -> Self {
        Self::Natural {
            css_px: pixels.map(f64::from),
            ratio: pixels,
        }
    }

    pub fn ratio(self) -> Option<[u32; 2]> {
        match self {
            Self::Natural { ratio, .. } | Self::RatioOnly { ratio, .. } if !ratio.contains(&0) => {
                Some(ratio)
            }
            _ => None,
        }
    }

    pub fn dimensions(self) -> Option<[f64; 2]> {
        match self {
            Self::Natural { css_px, .. } if css_px.iter().all(|v| v.is_finite() && *v > 0.0) => {
                Some(css_px)
            }
            _ => None,
        }
    }
}
