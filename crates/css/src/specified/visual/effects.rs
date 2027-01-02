use super::*;

type SpecifiedShadow = Shadow<CssLengthValue, Option<SpecifiedColor>>;

impl VisualParser {
    pub(super) fn shadows(
        &self,
        components: &[&ValueComponent],
        box_shadow: bool,
    ) -> Result<Option<Arc<[SpecifiedShadow]>>, SpecifiedValueParseError> {
        if self.is_none(components)? {
            return Ok(None);
        }
        components
            .split(|component| comma(component))
            .map(|part| self.shadow(part, box_shadow))
            .collect::<Result<Arc<[_]>, _>>()
            .map(Some)
    }

    fn shadow(
        &self,
        part: &[&ValueComponent],
        box_shadow: bool,
    ) -> Result<SpecifiedShadow, SpecifiedValueParseError> {
        let is_length = |component: &&ValueComponent| {
            matches!(
                component,
                ValueComponent::Token(ValueToken::Dimension { .. } | ValueToken::Number { .. })
            )
        };
        let first = part
            .iter()
            .position(is_length)
            .ok_or_else(|| self.error(ErrorKind::UnexpectedComponentCount))?;
        let count = part[first..]
            .iter()
            .take_while(|component| is_length(component))
            .count();
        let [x, y, optional @ ..] = &part[first..first + count] else {
            return Err(self.error(ErrorKind::UnexpectedComponentCount));
        };
        if optional.len() > if box_shadow { 2 } else { 1 } {
            return Err(self.error(ErrorKind::UnexpectedComponentCount));
        }
        let blur = optional
            .first()
            .map(|value| self.length(value))
            .transpose()?;
        if let Some(value) = &blur
            && value.numeric_value() < 0.0
        {
            return Err(self.error(ErrorKind::NegativeLengthNotAllowed));
        }
        let spread = optional
            .get(1)
            .map(|value| self.length(value))
            .transpose()?;
        let mut color = None;
        let mut inset = false;
        for component in part[..first].iter().chain(&part[first + count..]) {
            if self.keyword(component)?.as_deref() == Some("inset") && box_shadow && !inset {
                inset = true;
            } else if color.is_none() {
                color = Some(self.color(component)?);
            } else {
                return Err(self.error(ErrorKind::UnsupportedComponent));
            }
        }
        Ok(Shadow {
            x: self.length(x)?,
            y: self.length(y)?,
            blur,
            spread,
            inset,
            color: color.flatten(),
        })
    }

    pub(super) fn effect_list<T>(
        &self,
        components: &[&ValueComponent],
        mut parse: impl FnMut(&ValueFunction) -> Result<T, SpecifiedValueParseError>,
    ) -> Result<Option<Arc<[T]>>, SpecifiedValueParseError> {
        if self.is_none(components)? {
            return Ok(None);
        }
        components
            .iter()
            .map(|component| {
                let ValueComponent::Function(function) = component else {
                    return Err(unsupported_component_error(self.property, component));
                };
                parse(function)
            })
            .collect::<Result<Arc<[_]>, _>>()
            .map(Some)
    }

    pub(super) fn transform(
        &self,
        function: &ValueFunction,
    ) -> Result<TransformFunction<CssLengthPercentageValue>, SpecifiedValueParseError> {
        use TransformFunction::*;
        let name = self.function_name(function)?;
        let components = function_components(function);
        let args = components
            .split(|component| comma(component))
            .map(|part| self.one(part))
            .collect::<Result<Vec<_>, _>>()?;
        let number = |value| self.number(value, false);
        let scale = |value| self.number(value, true);
        let angle = |value| self.angle(value, true);
        let length = |value| self.length_percentage(value).map(Some);
        let zero = scalar(0.0);
        let one = scalar(1.0);
        Ok(match (name.as_str(), args.as_slice()) {
            ("matrix", &[a, b, c, d, x, y]) => Matrix([
                number(a)?,
                number(b)?,
                number(c)?,
                number(d)?,
                number(x)?,
                number(y)?,
            ]),
            ("translate" | "translatex", &[x]) => Translate([length(x)?, None]),
            ("translate", &[x, y]) => Translate([length(x)?, length(y)?]),
            ("translatey", &[y]) => Translate([None, length(y)?]),
            ("scale", &[value]) => Scale([scale(value)?; 2]),
            ("scale", &[x, y]) => Scale([scale(x)?, scale(y)?]),
            ("scalex", &[x]) => Scale([scale(x)?, one]),
            ("scaley", &[y]) => Scale([one, scale(y)?]),
            ("rotate", &[value]) => Rotate(angle(value)?),
            ("skew" | "skewx", &[x]) => Skew([angle(x)?, zero]),
            ("skew", &[x, y]) => Skew([angle(x)?, angle(y)?]),
            ("skewy", &[y]) => Skew([zero, angle(y)?]),
            (
                "matrix" | "translate" | "translatex" | "translatey" | "scale" | "scalex"
                | "scaley" | "rotate" | "skew" | "skewx" | "skewy",
                _,
            ) => return Err(self.error(ErrorKind::UnexpectedComponentCount)),
            _ => return Err(self.error(ErrorKind::UnsupportedFunction)),
        })
    }

    pub(super) fn filter(
        &self,
        function: &ValueFunction,
    ) -> Result<FilterFunction<CssLengthValue>, SpecifiedValueParseError> {
        let name = self.function_name(function)?;
        if !matches!(
            name.as_str(),
            "blur" | "brightness" | "contrast" | "grayscale" | "opacity"
        ) {
            return Err(self.error(ErrorKind::UnsupportedFunction));
        }
        let components = function_components(function);
        let arg = match *components.as_slice() {
            [] => None,
            [arg] => Some(arg),
            _ => return Err(self.error(ErrorKind::UnexpectedComponentCount)),
        };
        if name == "blur" {
            return Ok(FilterFunction::Blur(
                arg.map(|value| self.length(value)).transpose()?,
            ));
        }
        let value = arg
            .map(|value| self.number(value, true))
            .transpose()?
            .unwrap_or_else(|| scalar(1.0));
        if value.get() < 0.0 {
            return Err(self.error(ErrorKind::NumberOutOfRange));
        }
        Ok(match name.as_str() {
            "brightness" => FilterFunction::Brightness(value),
            "contrast" => FilterFunction::Contrast(value),
            "grayscale" => FilterFunction::Grayscale(value),
            "opacity" => FilterFunction::Opacity(value),
            _ => unreachable!("checked filter name"),
        })
    }
}
