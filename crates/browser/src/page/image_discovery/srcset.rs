//! HTML source-set tokenization. Addressing happens after syntax admission.

use super::{CandidateInput, CandidateNotices};

pub(super) fn ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CandidateSyntaxError {
    UnsupportedDescriptor,
    InvalidDensitySyntax,
    DensityOutOfRange,
    NegativeDensity,
    InvalidWidth,
    InvalidHeight,
    ConflictingDescriptors,
    HeightWithoutWidth,
}

pub(super) enum ImageDescriptor<'dom> {
    Omitted,
    Density(f64),
    WidthDeferred(PositiveDecimal<'dom>),
}

// The exact width is retained for later source-size processing. The current
// observation exposes only its category in the public debug projection.
pub(super) struct PositiveDecimal<'dom>(&'dom str);

impl<'dom> PositiveDecimal<'dom> {
    fn new(digits: &'dom str) -> Option<Self> {
        if !decimal_digits(digits) {
            return None;
        }
        let canonical = digits.trim_start_matches('0');
        (!canonical.is_empty()).then_some(Self(canonical))
    }

    pub(super) fn digits(&self) -> &'dom str {
        self.0
    }

    pub(super) fn supported_width(&self) -> Option<u32> {
        let digits = self.digits();
        // Canonical digits have no leading zeroes. A u32 has at most ten.
        if digits.len() > 10 {
            return None;
        }
        digits.parse().ok()
    }
}

fn decimal_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) enum ParsedSrcsetEntry<'dom> {
    UnexpectedSeparator,
    Candidate {
        input: CandidateInput<'dom>,
        descriptor: Result<ImageDescriptor<'dom>, CandidateSyntaxError>,
    },
}

pub(super) struct SrcsetCursor<'dom> {
    input: &'dom str,
    position: usize,
}

impl<'dom> SrcsetCursor<'dom> {
    pub(super) fn new(input: &'dom str) -> Self {
        Self { input, position: 0 }
    }

    pub(super) fn next_entry(&mut self) -> Option<ParsedSrcsetEntry<'dom>> {
        let bytes = self.input.as_bytes();
        let mut separator_error = false;
        while let Some(&byte) = bytes.get(self.position) {
            if byte == b',' {
                separator_error = true;
            } else if !ascii_whitespace(byte) {
                break;
            }
            self.position += 1;
        }
        if separator_error {
            return Some(ParsedSrcsetEntry::UnexpectedSeparator);
        }
        if self.position == bytes.len() {
            return None;
        }

        // All slice boundaries are ASCII delimiters or the end of the string.
        let start = self.position;
        while let Some(&byte) = bytes.get(self.position) {
            if ascii_whitespace(byte) {
                break;
            }
            self.position += 1;
        }
        let token = &self.input[start..self.position];
        let url_token = token.trim_end_matches(',');
        if url_token.len() != token.len() {
            return Some(ParsedSrcsetEntry::Candidate {
                input: CandidateInput {
                    url_token,
                    notices: CandidateNotices {
                        multiple_trailing_commas: token.len() - url_token.len() > 1,
                        ..CandidateNotices::default()
                    },
                },
                descriptor: Ok(ImageDescriptor::Omitted),
            });
        }

        let descriptors = self.descriptors();
        let input = CandidateInput {
            url_token,
            notices: CandidateNotices {
                future_compat_height_count: descriptors.height_markers,
                ..CandidateNotices::default()
            },
        };
        Some(ParsedSrcsetEntry::Candidate {
            input,
            descriptor: descriptors.finish(),
        })
    }

    fn descriptors(&mut self) -> Descriptors<'dom> {
        enum State {
            Descriptor,
            Parentheses,
            AfterDescriptor,
        }

        let bytes = self.input.as_bytes();
        while bytes
            .get(self.position)
            .is_some_and(|&byte| ascii_whitespace(byte))
        {
            self.position += 1;
        }
        let mut start = self.position;
        let mut state = State::Descriptor;
        let mut descriptors = Descriptors::default();
        while let Some(&byte) = bytes.get(self.position) {
            match state {
                State::Descriptor if ascii_whitespace(byte) => {
                    descriptors.observe(&self.input[start..self.position]);
                    state = State::AfterDescriptor;
                }
                State::Descriptor if byte == b',' => {
                    descriptors.observe(&self.input[start..self.position]);
                    self.position += 1;
                    return descriptors;
                }
                State::Descriptor if byte == b'(' => state = State::Parentheses,
                State::Parentheses if byte == b')' => state = State::Descriptor,
                State::AfterDescriptor if !ascii_whitespace(byte) => {
                    start = self.position;
                    state = State::Descriptor;
                    continue;
                }
                _ => {}
            }
            self.position += 1;
        }
        if !matches!(state, State::AfterDescriptor) {
            descriptors.observe(&self.input[start..self.position]);
        }
        descriptors
    }
}

#[derive(Default)]
struct Descriptors<'dom> {
    width: Option<PositiveDecimal<'dom>>,
    density: Option<f64>,
    height: bool,
    height_markers: usize,
    error: Option<CandidateSyntaxError>,
}

impl<'dom> Descriptors<'dom> {
    fn observe(&mut self, token: &'dom str) {
        use CandidateSyntaxError::*;

        let result = if let Some(number) = token.strip_suffix('x') {
            parse_density(number).and_then(|density| {
                if self.width.is_some() || self.density.is_some() || self.height {
                    return Err(ConflictingDescriptors);
                }
                self.density = Some(density);
                Ok(())
            })
        } else if let Some(number) = token.strip_suffix('w') {
            if self.width.is_some() || self.density.is_some() {
                Err(ConflictingDescriptors)
            } else {
                PositiveDecimal::new(number)
                    .ok_or(InvalidWidth)
                    .map(|width| {
                        self.width = Some(width);
                    })
            }
        } else if let Some(number) = token.strip_suffix('h') {
            if !decimal_digits(number) {
                Err(InvalidHeight)
            } else {
                // There cannot be more markers than bytes already consumed by
                // the cursor. Keep scanning even after a candidate error.
                self.height_markers += 1;
                if self.height || self.density.is_some() {
                    Err(ConflictingDescriptors)
                } else if number.bytes().all(|byte| byte == b'0') {
                    Err(InvalidHeight)
                } else {
                    self.height = true;
                    Ok(())
                }
            }
        } else if token.is_empty() {
            return;
        } else {
            Err(UnsupportedDescriptor)
        };

        if let Err(error) = result {
            self.error.get_or_insert(error);
        }
    }

    fn finish(self) -> Result<ImageDescriptor<'dom>, CandidateSyntaxError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if let Some(width) = self.width {
            return Ok(ImageDescriptor::WidthDeferred(width));
        }
        if self.height {
            return Err(CandidateSyntaxError::HeightWithoutWidth);
        }
        Ok(self
            .density
            .map_or(ImageDescriptor::Omitted, ImageDescriptor::Density))
    }
}

fn parse_density(input: &str) -> Result<f64, CandidateSyntaxError> {
    use CandidateSyntaxError::*;

    // HTML requires the full valid-floating-point-number grammar before using
    // the rounded result. FromStr alone also accepts non-HTML spellings.
    let bytes = input.as_bytes();
    let mut position = usize::from(bytes.first() == Some(&b'-'));
    let integer_digits = consume_digits(bytes, &mut position);
    if bytes.get(position) == Some(&b'.') {
        position += 1;
        if consume_digits(bytes, &mut position) == 0 {
            return Err(InvalidDensitySyntax);
        }
    } else if integer_digits == 0 {
        return Err(InvalidDensitySyntax);
    }
    if matches!(bytes.get(position), Some(b'e' | b'E')) {
        position += 1;
        if matches!(bytes.get(position), Some(b'+' | b'-')) {
            position += 1;
        }
        if consume_digits(bytes, &mut position) == 0 {
            return Err(InvalidDensitySyntax);
        }
    }
    if position != bytes.len() {
        return Err(InvalidDensitySyntax);
    }

    let number = input.parse::<f64>().map_err(|_| DensityOutOfRange)?;
    if !number.is_finite() {
        return Err(DensityOutOfRange);
    }
    if number < 0.0 {
        return Err(NegativeDensity);
    }
    Ok(if number == 0.0 { 0.0 } else { number })
}

fn consume_digits(bytes: &[u8], position: &mut usize) -> usize {
    let start = *position;
    while bytes.get(*position).is_some_and(u8::is_ascii_digit) {
        *position += 1;
    }
    *position - start
}
