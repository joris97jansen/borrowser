//! Unicode line opportunities in processed text. Width and CSS tailoring belong to Layout.

use unicode_linebreak::{BreakOpportunity, linebreaks};
use unicode_segmentation::UnicodeSegmentation;

/// A boundary between extended grapheme clusters, at a UTF-8 byte offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boundary {
    pub offset: usize,
    pub unicode: bool,
    pub between_letters: bool,
}

/// Enumerate interior boundaries. The caller handles forced breaks while
/// processing whitespace and supplies a separate stretch for each forced line.
/// Discretionary hyphens require visible glyph insertion and are deferred.
pub fn boundaries(text: &str) -> impl Iterator<Item = Boundary> {
    let mut breaks = linebreaks(text).peekable();
    let mut graphemes = text.grapheme_indices(true);
    let mut previous = graphemes.next().map(|(_, grapheme)| grapheme);
    graphemes.map(move |(offset, next)| {
        let before = previous.replace(next).expect("preceding grapheme");
        while breaks.peek().is_some_and(|&(at, _)| at < offset) {
            breaks.next();
        }
        let unicode = breaks.next_if(|&(at, _)| at == offset)
            == Some((offset, BreakOpportunity::Allowed))
            && !before.ends_with('\u{00ad}');
        Boundary {
            offset,
            unicode,
            between_letters: before.starts_with(char::is_alphanumeric)
                && next.starts_with(char::is_alphanumeric),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn am7_default_and_grapheme_boundaries_are_independent() {
        let allowed = |text| {
            boundaries(text)
                .filter(|boundary| boundary.unicode)
                .map(|boundary| boundary.offset)
                .collect::<Vec<_>>()
        };
        assert_eq!(allowed("one two-three"), [4, 8]);
        assert_eq!(allowed("( two) a\u{00a0}b"), [7]);
        assert_eq!(allowed("日、本"), [6]);
        assert!(allowed("ภาษาไทย").is_empty());
        assert!(allowed("ab\u{00ad}cd").is_empty());
        assert_eq!(
            boundaries("a\u{0301}👩\u{200d}💻b")
                .map(|boundary| boundary.offset)
                .collect::<Vec<_>>(),
            [3, 14]
        );
    }
}
