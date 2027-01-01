use std::fmt;

use super::{
    ButtonKind, ControlKind, ControlValue, FormControl, InputKind, controls::is_html_space,
};
use crate::Node;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationExclusion {
    Disabled,
    ReadOnly,
    Datalist,
    BarredType,
    UnsupportedType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidityFailure {
    ValueMissing,
    TypeMismatch,
    TooShort,
    TooLong,
    RangeUnderflow,
    RangeOverflow,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ValidityFailures(u8);

impl ValidityFailures {
    fn insert_if(&mut self, failed: bool, reason: ValidityFailure) {
        if failed {
            self.0 |= 1 << reason as u8;
        }
    }

    pub fn iter(self) -> impl Iterator<Item = ValidityFailure> {
        use ValidityFailure::*;

        [
            ValueMissing,
            TypeMismatch,
            TooShort,
            TooLong,
            RangeUnderflow,
            RangeOverflow,
        ]
        .into_iter()
        .filter(move |reason| self.0 & (1 << *reason as u8) != 0)
    }
}

impl fmt::Debug for ValidityFailures {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_list().entries(self.iter()).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlValidity {
    Excluded(ValidationExclusion),
    Candidate(ValidityFailures),
}

impl ControlValidity {
    pub fn is_valid(self) -> Option<bool> {
        match self {
            Self::Excluded(_) => None,
            Self::Candidate(failures) => Some(failures.0 == 0),
        }
    }
}

/// Current state supplied by Browser from the same document as the control metadata.
pub enum ValidityInput<'a> {
    Editable { value: &'a str, user_edited: bool },
    Checkable { checked: bool, group_required: bool },
    Select { has_non_placeholder_selection: bool },
    Other,
}

#[derive(Clone, PartialEq)]
pub(super) struct Constraints {
    readonly_attribute: bool,
    limits: Limits,
}

#[derive(Clone, PartialEq)]
enum Limits {
    None,
    Length {
        min: Option<usize>,
        max: Option<usize>,
    },
    Range {
        min: Option<f64>,
        max: Option<f64>,
    },
}

impl Constraints {
    pub(super) fn from_node(node: &Node, kind: ControlKind) -> Self {
        let limits = match kind {
            ControlKind::Input(InputKind::Number) => Limits::Range {
                min: node.attr("min").and_then(parse_number_bound),
                max: node.attr("max").and_then(parse_number_bound),
            },
            ControlKind::Textarea => length_limits(node),
            ControlKind::Input(kind) if kind.is_text_control() => length_limits(node),
            _ => Limits::None,
        };
        Self {
            readonly_attribute: matches!(kind, ControlKind::Input(_) | ControlKind::Textarea)
                && node.has_attr("readonly"),
            limits,
        }
    }
}

fn length_limits(node: &Node) -> Limits {
    Limits::Length {
        min: node.attr("minlength").and_then(parse_length_bound),
        max: node.attr("maxlength").and_then(parse_length_bound),
    }
}

impl FormControl {
    fn validation_exclusion(&self) -> Option<ValidationExclusion> {
        use ValidationExclusion::*;

        if self.disabled {
            return Some(Disabled);
        }
        if self.constraints.readonly_attribute {
            return Some(ReadOnly);
        }
        if self.in_datalist {
            return Some(Datalist);
        }
        match self.kind {
            ControlKind::Input(InputKind::Unsupported) => Some(UnsupportedType),
            ControlKind::Input(
                InputKind::Hidden | InputKind::Button(ButtonKind::Reset | ButtonKind::Button),
            )
            | ControlKind::Button(ButtonKind::Reset | ButtonKind::Button)
            | ControlKind::Option => Some(BarredType),
            _ => None,
        }
    }

    pub fn validate(
        &self,
        input: ValidityInput<'_>,
        is_valid_absolute_url: impl FnOnce(&str) -> bool,
    ) -> ControlValidity {
        use ValidityFailure::*;

        if let Some(reason) = self.validation_exclusion() {
            return ControlValidity::Excluded(reason);
        }

        let mut failures = ValidityFailures::default();
        match input {
            ValidityInput::Editable { value, user_edited } => {
                failures.insert_if(self.required && value.is_empty(), ValueMissing);
                if !value.is_empty() {
                    let type_mismatch = match self.kind {
                        ControlKind::Input(InputKind::Email) => {
                            if matches!(self.value, ControlValue::Editable { multiple: true, .. }) {
                                !value.split(',').all(valid_email_address)
                            } else {
                                !valid_email_address(value)
                            }
                        }
                        ControlKind::Input(InputKind::Url) => !is_valid_absolute_url(value),
                        _ => false,
                    };
                    failures.insert_if(type_mismatch, TypeMismatch);
                    self.constraints
                        .limits
                        .check(value, user_edited, &mut failures);
                }
            }
            ValidityInput::Checkable {
                checked,
                group_required,
            } => {
                failures.insert_if((self.required || group_required) && !checked, ValueMissing);
            }
            ValidityInput::Select {
                has_non_placeholder_selection,
            } => {
                failures.insert_if(
                    self.required && !has_non_placeholder_selection,
                    ValueMissing,
                );
            }
            ValidityInput::Other => {}
        }
        ControlValidity::Candidate(failures)
    }
}

impl Limits {
    fn check(&self, value: &str, user_edited: bool, failures: &mut ValidityFailures) {
        use ValidityFailure::*;

        match *self {
            Self::Length { min, max } if user_edited && (min.is_some() || max.is_some()) => {
                let length = value.encode_utf16().count();
                failures.insert_if(min.is_some_and(|min| length < min), TooShort);
                failures.insert_if(max.is_some_and(|max| length > max), TooLong);
            }
            Self::Range { min, max } if min.is_some() || max.is_some() => {
                if let Some(number) = finite_number(value) {
                    failures.insert_if(min.is_some_and(|min| number < min), RangeUnderflow);
                    failures.insert_if(max.is_some_and(|max| number > max), RangeOverflow);
                }
            }
            _ => {}
        }
    }
}

fn valid_email_address(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&byte))
        && domain.split('.').all(|label| {
            let bytes = label.as_bytes();
            bytes.len() <= 63
                && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
                && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
                && bytes
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        })
}

fn parse_length_bound(value: &str) -> Option<usize> {
    let value = value.trim_start_matches(is_html_space);
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if !digits.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    let bound = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0usize, |bound, digit| {
            bound
                .saturating_mul(10)
                .saturating_add(usize::from(digit - b'0'))
        });
    (!value.starts_with('-') || bound == 0).then_some(bound)
}

fn parse_number_bound(value: &str) -> Option<f64> {
    fn digit_count(value: &str) -> usize {
        value.bytes().take_while(u8::is_ascii_digit).count()
    }

    // HTML's floating-point parser accepts a numeric prefix, leading ASCII
    // whitespace and a leading plus. An unfinished exponent is ignored.
    let value = value.trim_start_matches(is_html_space);
    let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
    let integer_len = digit_count(unsigned);
    let fraction = unsigned[integer_len..].strip_prefix('.');
    let fraction_len = fraction.map_or(0, digit_count);
    if integer_len == 0 && fraction_len == 0 {
        return None;
    }
    let mantissa_len =
        value.len() - unsigned.len() + integer_len + usize::from(fraction.is_some()) + fraction_len;
    let mut end = mantissa_len;
    if let Some(exponent) = value[mantissa_len..].strip_prefix(['e', 'E']) {
        let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        let count = digit_count(digits);
        if count != 0 {
            end += 1 + exponent.len() - digits.len() + count;
        }
    }
    finite_number(&value[..end])
}

fn finite_number(value: &str) -> Option<f64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}
