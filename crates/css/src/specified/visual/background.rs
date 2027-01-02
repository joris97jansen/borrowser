use super::*;

impl VisualParser {
    pub(in crate::specified) fn layers<T>(
        &self,
        components: &[&ValueComponent],
        mut parse: impl FnMut(&[&ValueComponent]) -> Result<T, SpecifiedValueParseError>,
    ) -> Result<BackgroundList<T>, SpecifiedValueParseError> {
        let values = components
            .split(|component| comma(component))
            .map(&mut parse)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(BackgroundList::from_nonempty(values))
    }

    pub(in crate::specified) fn image(
        &self,
        component: &ValueComponent,
    ) -> Result<CssImage<CssLengthPercentageValue, Option<SpecifiedColor>>, SpecifiedValueParseError>
    {
        let (text, quoted) = match component {
            ValueComponent::Token(ValueToken::Url { text, .. }) => (text, false),
            ValueComponent::Function(function) => {
                let name = self.function_name(function)?;
                match name.as_str() {
                    "linear-gradient" | "repeating-linear-gradient" => {
                        return self.linear_gradient(function, name.starts_with("repeating-"));
                    }
                    "url" => {
                        let args = function_components(function);
                        let [ValueComponent::Token(ValueToken::String { text, .. })] =
                            *args.as_slice()
                        else {
                            return Err(self.error(ErrorKind::UnsupportedUrl));
                        };
                        (text, true)
                    }
                    _ => return Err(self.error(ErrorKind::UnsupportedFunction)),
                }
            }
            _ if self.keyword(component)?.as_deref() == Some("none") => return Ok(CssImage::None),
            _ => return Err(unsupported_component_error(self.property, component)),
        };
        Ok(CssImage::Url(VisualUrl {
            text: decode_text(self.property, text, quoted)?.into(),
            stylesheet: None,
        }))
    }

    fn linear_gradient(
        &self,
        function: &ValueFunction,
        repeating: bool,
    ) -> Result<CssImage<CssLengthPercentageValue, Option<SpecifiedColor>>, SpecifiedValueParseError>
    {
        let args = function_components(function);
        let mut parts = args.split(|component| comma(component)).peekable();
        let first = parts
            .peek()
            .expect("split always produces a first component group");
        let direction = if first.first().is_some_and(|component| {
            matches!(
                component,
                ValueComponent::Token(ValueToken::Dimension { .. })
            )
        }) || first
            .first()
            .map(|component| self.keyword(component))
            .transpose()?
            .flatten()
            .as_deref()
            == Some("to")
        {
            self.gradient_direction(parts.next().expect("peeked first group"))?
        } else {
            GradientDirection::Degrees(scalar(180.0))
        };

        let mut stops = Vec::new();
        let mut stop_groups = 0;
        for part in parts {
            let [color, positions @ ..] = part else {
                return Err(self.error(ErrorKind::UnexpectedComponentCount));
            };
            if positions.len() > 2 {
                return Err(self.error(ErrorKind::UnexpectedComponentCount));
            }
            let color = self.color(color)?;
            let mut positions = positions.iter();
            let position = positions
                .next()
                .map(|value| self.length_percentage(value))
                .transpose()?;
            if let Some(second) = positions.next() {
                stops.push(GradientStop {
                    color: color.clone(),
                    position,
                });
                stops.push(GradientStop {
                    color,
                    position: Some(self.length_percentage(second)?),
                });
            } else {
                stops.push(GradientStop { color, position });
            }
            stop_groups += 1;
        }
        if stop_groups < 2 {
            return Err(self.error(ErrorKind::UnexpectedComponentCount));
        }
        Ok(CssImage::LinearGradient(Arc::new(LinearGradient {
            repeating,
            direction,
            stops: stops.into(),
        })))
    }

    fn gradient_direction(
        &self,
        components: &[&ValueComponent],
    ) -> Result<GradientDirection, SpecifiedValueParseError> {
        if let [angle] = *components {
            return self.angle(angle, false).map(GradientDirection::Degrees);
        }
        if self.keyword(components[0])?.as_deref() != Some("to") {
            return Err(self.error(ErrorKind::UnsupportedKeyword));
        }
        let sides = components[1..]
            .iter()
            .map(|component| self.keyword(component))
            .collect::<Result<Vec<_>, _>>()?;
        let [first, second] = match sides.as_slice() {
            [Some(first)] => [first.as_str(), ""],
            [Some(first), Some(second)] => [first.as_str(), second.as_str()],
            _ => return Err(self.error(ErrorKind::UnsupportedKeyword)),
        };
        use GradientDirection::*;
        Ok(match (first, second) {
            ("top", "") => Degrees(scalar(0.0)),
            ("right", "") => Degrees(scalar(90.0)),
            ("bottom", "") => Degrees(scalar(180.0)),
            ("left", "") => Degrees(scalar(270.0)),
            ("top", "left") | ("left", "top") => TopLeft,
            ("top", "right") | ("right", "top") => TopRight,
            ("bottom", "left") | ("left", "bottom") => BottomLeft,
            ("bottom", "right") | ("right", "bottom") => BottomRight,
            _ => return Err(self.error(ErrorKind::UnsupportedKeyword)),
        })
    }

    pub(in crate::specified) fn repeat(
        &self,
        components: &[&ValueComponent],
    ) -> Result<[BackgroundRepeat; 2], SpecifiedValueParseError> {
        use BackgroundRepeat::*;
        let keyword = |component| self.keyword(component);
        let axis = |value| match value {
            Some("repeat") => Ok(Repeat),
            Some("no-repeat") => Ok(NoRepeat),
            Some("space") => Ok(Space),
            Some("round") => Ok(Round),
            _ => Err(self.error(ErrorKind::UnsupportedKeyword)),
        };
        match *components {
            [one] => Ok(match keyword(one)?.as_deref() {
                Some("repeat-x") => [Repeat, NoRepeat],
                Some("repeat-y") => [NoRepeat, Repeat],
                value => [axis(value)?; 2],
            }),
            [x, y] => Ok([axis(keyword(x)?.as_deref())?, axis(keyword(y)?.as_deref())?]),
            _ => Err(self.error(ErrorKind::UnexpectedComponentCount)),
        }
    }

    pub(in crate::specified) fn background_box(
        &self,
        component: &ValueComponent,
    ) -> Result<BackgroundBox, SpecifiedValueParseError> {
        match self.keyword(component)?.as_deref() {
            Some("border-box") => Ok(BackgroundBox::Border),
            Some("padding-box") => Ok(BackgroundBox::Padding),
            Some("content-box") => Ok(BackgroundBox::Content),
            _ => Err(self.error(ErrorKind::UnsupportedKeyword)),
        }
    }

    pub(in crate::specified) fn attachment(
        &self,
        component: &ValueComponent,
    ) -> Result<BackgroundAttachment, SpecifiedValueParseError> {
        match self.keyword(component)?.as_deref() {
            Some("scroll") => Ok(BackgroundAttachment::Scroll),
            Some("fixed") => Ok(BackgroundAttachment::Fixed),
            Some("local") => Ok(BackgroundAttachment::Local),
            _ => Err(self.error(ErrorKind::UnsupportedKeyword)),
        }
    }

    pub(in crate::specified) fn size(
        &self,
        components: &[&ValueComponent],
    ) -> Result<BackgroundSize<CssLengthPercentageValue>, SpecifiedValueParseError> {
        let length = |component| {
            if self.keyword(component)?.as_deref() == Some("auto") {
                Ok(None)
            } else {
                self.length_percentage(component).map(Some)
            }
        };
        match *components {
            [value] => Ok(match self.keyword(value)?.as_deref() {
                Some("cover") => BackgroundSize::Cover,
                Some("contain") => BackgroundSize::Contain,
                _ => BackgroundSize::Explicit([length(value)?, None]),
            }),
            [x, y] => Ok(BackgroundSize::Explicit([length(x)?, length(y)?])),
            _ => Err(self.error(ErrorKind::UnexpectedComponentCount)),
        }
    }

    pub(in crate::specified) fn position(
        &self,
        components: &[&ValueComponent],
    ) -> Result<[PositionComponent<CssLengthPercentageValue>; 2], SpecifiedValueParseError> {
        use PositionComponent::{Center, End, LengthPercentage, Start};
        let axis = |name, horizontal| match (name, horizontal) {
            ("left", true) | ("top", false) => Some(Start),
            ("right", true) | ("bottom", false) => Some(End),
            ("center", _) => Some(Center),
            _ => None,
        };
        let position = |component, name, horizontal| match name {
            Some(name) => {
                axis(name, horizontal).ok_or_else(|| self.error(ErrorKind::UnsupportedKeyword))
            }
            None => self.length_percentage(component).map(LengthPercentage),
        };
        match *components {
            [one] => match self.keyword(one)?.as_deref() {
                Some("top") => Ok([Center, Start]),
                Some("bottom") => Ok([Center, End]),
                name => Ok([position(one, name, true)?, Center]),
            },
            [first, second] => {
                let x = self.keyword(first)?;
                let y = self.keyword(second)?;
                if let (Some(first), Some(second)) = (x.as_deref(), y.as_deref())
                    && let (Some(y), Some(x)) = (axis(first, false), axis(second, true))
                {
                    return Ok([x, y]);
                }
                Ok([
                    position(first, x.as_deref(), true)?,
                    position(second, y.as_deref(), false)?,
                ])
            }
            _ => Err(self.error(ErrorKind::UnexpectedComponentCount)),
        }
    }
}
