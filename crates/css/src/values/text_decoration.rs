use super::LengthPercentage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDecorationLine {
    Underline = 1,
    Overline = 2,
    LineThrough = 4,
    Blink = 8,
}

impl TextDecorationLine {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Underline => "underline",
            Self::Overline => "overline",
            Self::LineThrough => "line-through",
            Self::Blink => "blink",
        }
    }
}

/// A set of distinct line keywords. The empty set represents `none`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextDecorationLines(u8);

impl TextDecorationLines {
    pub const NONE: Self = Self(0);
    pub const UNDERLINE: Self = Self(TextDecorationLine::Underline as u8);

    pub fn contains(self, line: TextDecorationLine) -> bool {
        self.0 & line as u8 != 0
    }

    pub(crate) fn insert(&mut self, line: TextDecorationLine) -> bool {
        let added = !self.contains(line);
        self.0 |= line as u8;
        added
    }

    pub(crate) fn write_css_text(self, out: &mut impl std::fmt::Write) -> std::fmt::Result {
        if self == Self::NONE {
            return out.write_str("none");
        }
        let mut separator = "";
        for line in [
            TextDecorationLine::Underline,
            TextDecorationLine::Overline,
            TextDecorationLine::LineThrough,
            TextDecorationLine::Blink,
        ] {
            if self.contains(line) {
                out.write_str(separator)?;
                out.write_str(line.as_css_keyword())?;
                separator = " ";
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDecorationColor {
    CurrentColor,
    Rgba((u8, u8, u8, u8)),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDecorationStyle {
    Solid,
    Double,
}

impl TextDecorationStyle {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Double => "double",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextDecorationThickness {
    Auto,
    FromFont,
    LengthPercentage(LengthPercentage),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextUnderlinePosition {
    Auto,
    FromFont,
    Under,
}

impl TextUnderlinePosition {
    pub fn as_css_keyword(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::FromFont => "from-font",
            Self::Under => "under",
        }
    }
}
