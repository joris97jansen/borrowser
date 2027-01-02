use std::fmt::Write;

use super::*;

impl SpecifiedVisualValue {
    pub(crate) fn to_css_text(&self) -> String {
        self.format(
            CssLengthPercentageValue::to_css_text,
            CssLengthValue::to_css_text,
            |color| {
                color
                    .as_ref()
                    .map_or_else(|| "currentcolor".into(), SpecifiedColor::to_css_text)
            },
            |url| {
                let mut out = String::from("url(\"");
                for ch in url.text().chars() {
                    if matches!(ch, '"' | '\\') || ch.is_control() {
                        write!(out, "\\{:x} ", u32::from(ch)).expect("write to string");
                    } else {
                        out.push(ch);
                    }
                }
                out.push_str("\")");
                out
            },
        )
    }
}

impl ComputedVisualValue {
    pub(crate) fn to_debug_label(
        &self,
        length: impl Fn(&LengthPercentage) -> String,
        absolute: impl Fn(Length) -> String,
    ) -> String {
        self.format(
            length,
            |value| absolute(*value),
            |color| match color {
                VisualColor::CurrentColor => "currentcolor".into(),
                VisualColor::Rgba((r, g, b, a)) => format!("rgba({r}, {g}, {b}, {a})"),
            },
            |_| "url(<redacted>)".into(),
        )
    }
}

impl<L, A, C> VisualValue<L, A, C> {
    fn format(
        &self,
        length: impl Fn(&L) -> String,
        absolute: impl Fn(&A) -> String,
        color: impl Fn(&C) -> String,
        url: impl Fn(&VisualUrl) -> String,
    ) -> String {
        let position = |pair: &[PositionComponent<L>; 2]| {
            let axis = |value: &PositionComponent<L>, start: &str, end: &str| match value {
                PositionComponent::Start => start.into(),
                PositionComponent::Center => "center".into(),
                PositionComponent::End => end.into(),
                PositionComponent::LengthPercentage(value) => length(value),
            };
            format!(
                "{} {}",
                axis(&pair[0], "left", "right"),
                axis(&pair[1], "top", "bottom")
            )
        };
        let degrees = |angle: CssNumberScalar| format!("{}deg", angle.get());
        let optional_length = |value: &Option<L>, initial: &str| {
            value.as_ref().map_or_else(|| initial.into(), &length)
        };
        let optional_absolute =
            |value: &Option<A>| value.as_ref().map_or_else(|| "0px".into(), &absolute);
        let box_keyword = |value: &BackgroundBox| match value {
            BackgroundBox::Border => "border-box",
            BackgroundBox::Padding => "padding-box",
            BackgroundBox::Content => "content-box",
        };
        match self {
            Self::BackgroundImage(images) => join(images.as_slice(), ", ", |image| match image {
                CssImage::None => "none".into(),
                CssImage::Url(value) => url(value),
                CssImage::LinearGradient(gradient) => {
                    let direction = match gradient.direction {
                        GradientDirection::Degrees(value) => degrees(value),
                        GradientDirection::TopLeft => "to top left".into(),
                        GradientDirection::TopRight => "to top right".into(),
                        GradientDirection::BottomLeft => "to bottom left".into(),
                        GradientDirection::BottomRight => "to bottom right".into(),
                    };
                    let stops = join(&gradient.stops, ", ", |stop| {
                        let mut text = color(&stop.color);
                        if let Some(position) = &stop.position {
                            text.push(' ');
                            text.push_str(&length(position));
                        }
                        text
                    });
                    let prefix = if gradient.repeating { "repeating-" } else { "" };
                    format!("{prefix}linear-gradient({direction}, {stops})")
                }
            }),
            Self::BackgroundRepeat(values) => join(values.as_slice(), ", ", |pair| {
                let [x, y] = pair.map(|axis| match axis {
                    BackgroundRepeat::Repeat => "repeat",
                    BackgroundRepeat::NoRepeat => "no-repeat",
                    BackgroundRepeat::Space => "space",
                    BackgroundRepeat::Round => "round",
                });
                if x == y { x.into() } else { format!("{x} {y}") }
            }),
            Self::BackgroundPosition(values) => join(values.as_slice(), ", ", position),
            Self::BackgroundSize(values) => join(values.as_slice(), ", ", |value| match value {
                BackgroundSize::Cover => "cover".into(),
                BackgroundSize::Contain => "contain".into(),
                BackgroundSize::Explicit([x, y]) => format!(
                    "{} {}",
                    optional_length(x, "auto"),
                    optional_length(y, "auto")
                ),
            }),
            Self::BackgroundOrigin(values) | Self::BackgroundClip(values) => {
                join(values.as_slice(), ", ", |value| box_keyword(value).into())
            }
            Self::BackgroundAttachment(values) => {
                join(values.as_slice(), ", ", |value| match value {
                    BackgroundAttachment::Scroll => "scroll".into(),
                    BackgroundAttachment::Fixed => "fixed".into(),
                    BackgroundAttachment::Local => "local".into(),
                })
            }
            Self::CornerRadius([x, y]) => format!("{} {}", length(x), length(y)),
            Self::BoxShadow(shadows) | Self::TextShadow(shadows) => {
                format_list(shadows, ", ", |shadow| {
                    let mut text = format!(
                        "{} {} {}",
                        absolute(&shadow.x),
                        absolute(&shadow.y),
                        optional_absolute(&shadow.blur)
                    );
                    if matches!(self, Self::BoxShadow(_)) {
                        text.push(' ');
                        text.push_str(&optional_absolute(&shadow.spread));
                    }
                    text.push(' ');
                    text.push_str(&color(&shadow.color));
                    if shadow.inset {
                        text.push_str(" inset");
                    }
                    text
                })
            }
            Self::Opacity(value) => value.get().to_string(),
            Self::Transform(values) => format_list(values, " ", |value| match value {
                TransformFunction::Matrix(values) => format!(
                    "matrix({})",
                    join(values, ", ", |value| value.get().to_string())
                ),
                TransformFunction::Translate([x, y]) => format!(
                    "translate({}, {})",
                    optional_length(x, "0px"),
                    optional_length(y, "0px")
                ),
                TransformFunction::Scale([x, y]) => format!("scale({}, {})", x.get(), y.get()),
                TransformFunction::Rotate(angle) => format!("rotate({})", degrees(*angle)),
                TransformFunction::Skew([x, y]) => {
                    format!("skew({}, {})", degrees(*x), degrees(*y))
                }
            }),
            Self::TransformOrigin(pair) => position(pair),
            Self::Filter(values) => format_list(values, " ", |value| match value {
                FilterFunction::Blur(value) => format!("blur({})", optional_absolute(value)),
                FilterFunction::Brightness(value) => format!("brightness({})", value.get()),
                FilterFunction::Contrast(value) => format!("contrast({})", value.get()),
                FilterFunction::Grayscale(value) => format!("grayscale({})", value.get()),
                FilterFunction::Opacity(value) => format!("opacity({})", value.get()),
            }),
        }
    }
}

fn join<T>(values: &[T], separator: &str, format: impl FnMut(&T) -> String) -> String {
    values
        .iter()
        .map(format)
        .collect::<Vec<_>>()
        .join(separator)
}

fn format_list<T>(
    list: &Option<Arc<[T]>>,
    separator: &str,
    format: impl FnMut(&T) -> String,
) -> String {
    list.as_deref()
        .map_or_else(|| "none".into(), |values| join(values, separator, format))
}
