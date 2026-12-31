use std::{fmt, sync::Arc};

use super::Length;

// These types have identical specified and computed keyword sets.
macro_rules! typography_keywords {
    ($name:ident { $($variant:ident => $css:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub(crate) fn from_css_keyword(keyword: &str) -> Option<Self> {
                match keyword {
                    $($css => Some(Self::$variant),)+
                    _ => None,
                }
            }

            pub fn as_css_keyword(self) -> &'static str {
                match self {
                    $(Self::$variant => $css,)+
                }
            }
        }
    };
}

typography_keywords!(GenericFontFamily {
    Serif => "serif",
    SansSerif => "sans-serif",
    Monospace => "monospace",
    Cursive => "cursive",
    Fantasy => "fantasy",
    SystemUi => "system-ui",
    UiSerif => "ui-serif",
    UiSansSerif => "ui-sans-serif",
    UiMonospace => "ui-monospace",
    UiRounded => "ui-rounded",
    Math => "math",
    Emoji => "emoji",
    Fangsong => "fangsong",
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontFamily {
    Generic(GenericFontFamily),
    Named(String),
}

/// Ordered family preferences. Descendants share the authored list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontFamilyList(Option<Arc<[FontFamily]>>);

impl FontFamilyList {
    const INITIAL: [FontFamily; 1] = [FontFamily::Generic(GenericFontFamily::SansSerif)];

    pub(crate) fn from_families(families: Vec<FontFamily>) -> Self {
        debug_assert!(!families.is_empty());
        if families == Self::INITIAL {
            Self::default()
        } else {
            Self(Some(families.into()))
        }
    }

    pub fn as_slice(&self) -> &[FontFamily] {
        self.0.as_deref().unwrap_or(&Self::INITIAL)
    }

    pub(crate) fn to_css_text(&self) -> String {
        let mut text = String::new();
        self.write_css_text(&mut text).expect("write string");
        text
    }

    pub(crate) fn write_css_text(&self, writer: &mut impl fmt::Write) -> fmt::Result {
        for (index, family) in self.as_slice().iter().enumerate() {
            if index != 0 {
                writer.write_str(", ")?;
            }
            match family {
                FontFamily::Generic(generic) => writer.write_str(generic.as_css_keyword())?,
                FontFamily::Named(name) => {
                    writer.write_char('"')?;
                    for ch in name.chars() {
                        match ch {
                            '"' | '\\' => {
                                writer.write_char('\\')?;
                                writer.write_char(ch)?;
                            }
                            '\u{1}'..='\u{1f}' | '\u{7f}' => {
                                write!(writer, "\\{:x} ", u32::from(ch))?;
                            }
                            _ => writer.write_char(ch)?,
                        }
                    }
                    writer.write_char('"')?;
                }
            }
        }
        Ok(())
    }
}

typography_keywords!(FontStyle {
    Normal => "normal",
    Italic => "italic",
    Oblique => "oblique",
});

/// Computed weight in the CSS range 1 through 1000.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontWeight(f32);

impl FontWeight {
    pub(crate) const NORMAL: Self = Self(400.0);
    pub(crate) const BOLD: Self = Self(700.0);

    /// Validates a CSS weight, including for font providers declaring static faces.
    pub fn from_number(weight: f64) -> Option<Self> {
        (1.0..=1000.0)
            .contains(&weight)
            .then_some(Self(weight as f32))
    }

    pub fn number(self) -> f32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Number(f32),
    Length(Length),
}

typography_keywords!(WhiteSpace {
    Normal => "normal",
    Nowrap => "nowrap",
    Pre => "pre",
    PreWrap => "pre-wrap",
    PreLine => "pre-line",
    BreakSpaces => "break-spaces",
});

typography_keywords!(TextAlign {
    Start => "start",
    End => "end",
    Left => "left",
    Right => "right",
    Center => "center",
    Justify => "justify",
});

typography_keywords!(VerticalAlign {
    Baseline => "baseline",
    Top => "top",
    Bottom => "bottom",
});

typography_keywords!(OverflowWrap {
    Normal => "normal",
    Anywhere => "anywhere",
    BreakWord => "break-word",
});

typography_keywords!(WordBreak {
    Normal => "normal",
    BreakAll => "break-all",
    KeepAll => "keep-all",
    BreakWord => "break-word",
});

typography_keywords!(TextTransform {
    None => "none",
    Capitalize => "capitalize",
    Uppercase => "uppercase",
    Lowercase => "lowercase",
});
