/// Parse the HTML integer prefix used by tabindex. Values outside the supported
/// signed 32-bit range fall back to the element's default focusability.
pub fn parse_tabindex(value: &str) -> Option<i32> {
    let value = value.trim_start_matches(['\t', '\n', '\x0c', '\r', ' ']);
    let sign_len = usize::from(value.starts_with(['+', '-']));
    let digits = value[sign_len..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    value[..sign_len + digits].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::parse_tabindex;

    #[test]
    fn ar7_tabindex_uses_html_integer_prefix_and_signed_bounds() {
        for (value, parsed) in [
            ("0", Some(0)),
            ("-0", Some(0)),
            ("\t\n\x0c\r +12tail", Some(12)),
            ("-2147483648", Some(i32::MIN)),
            ("2147483647", Some(i32::MAX)),
            ("2147483648", None),
            ("-2147483649", None),
            ("- 2", None),
            ("+", None),
            ("", None),
            ("\u{00a0}2", None),
            ("\x0b2", None),
            ("２", None),
        ] {
            assert_eq!(parse_tabindex(value), parsed, "{value:?}");
        }
    }
}
