use super::cursor::ByteCursor;
use crate::{PropertyId, PropertyLengthSignPolicy, PropertySpecifiedValueKind};

const DISPLAY_VALUES: &[&str] = &[
    "block",
    "inline",
    "inline-block",
    "list-item",
    "none",
    "grid",
];

const OVERFLOW_VALUES: &[&str] = &["visible", "hidden", "clip", "scroll", "auto", "overlay"];

const POSITION_VALUES: &[&str] = &[
    "static", "relative", "absolute", "fixed", "sticky", "center",
];

const COLOR_VALUES: &[&str] = &[
    "red",
    "#112233",
    "#00ff00",
    "transparent",
    "#12",
    "rgb(1,2,3)",
];

pub(crate) fn synthesized_supported_stylesheet_suite(bytes: &[u8], raw_css: &str) -> Vec<String> {
    let mut cursor = ByteCursor::new(bytes);

    vec![
        raw_css.to_string(),
        format!(
            "body {{ color: {}; font-size: {}; }}\n\
             div#hero.alpha {{ width: {}; display: {}; overflow: {}; position: {}; }}\n\
             section > span.label {{ background-color: {}; padding-left: {}; }}\n\
             section + aside.note {{ max-width: {}; margin-top: {}; }}\n\
             [data-kind=\"promo\"] {{ min-width: {}; }}",
            cursor.choose_str(&COLOR_VALUES[..4]),
            supported_absolute_length_value(&mut cursor, false),
            supported_auto_length_value(&mut cursor),
            cursor.choose_str(&DISPLAY_VALUES[..5]),
            cursor.choose_str(&OVERFLOW_VALUES[..5]),
            cursor.choose_str(&POSITION_VALUES[..5]),
            cursor.choose_str(&COLOR_VALUES[..4]),
            supported_absolute_length_value(&mut cursor, false),
            supported_none_length_value(&mut cursor),
            supported_absolute_length_value(&mut cursor, true),
            supported_auto_length_value(&mut cursor),
        ),
    ]
}

pub(crate) fn synthesized_value_cases(
    property: PropertyId,
    raw_value: &str,
    seed: u64,
) -> Vec<String> {
    let seed_bytes = seed.to_le_bytes();
    let mut cursor = ByteCursor::new(&seed_bytes);

    vec![
        raw_value.to_string(),
        synthesized_value_for_property(property, &mut cursor, true),
        synthesized_value_for_property(property, &mut cursor, false),
    ]
}

fn synthesized_value_for_property(
    property: PropertyId,
    cursor: &mut ByteCursor<'_>,
    valid_bias: bool,
) -> String {
    match property.metadata().specified_value {
        PropertySpecifiedValueKind::Visual(kind) => {
            use crate::values::visual::VisualValueKind as K;
            if !valid_bias {
                return cursor
                    .choose_str(&["@", "none,", "var(--value)", "initial initial"])
                    .into();
            }
            match kind {
                K::BackgroundImage => "linear-gradient(to right, red, blue), url(photo.png)",
                K::BackgroundRepeat => "round space, repeat-x",
                K::BackgroundPosition => "top right, 30% 4px",
                K::BackgroundSize => "cover, auto 50%",
                K::BackgroundOrigin | K::BackgroundClip => "padding-box, content-box",
                K::BackgroundAttachment => "fixed, scroll",
                K::CornerRadius => "25% 5px",
                K::BoxShadow => "inset 1px 2px 3px -4px red",
                K::TextShadow => "1px 2px 3px currentcolor",
                K::Opacity => "25%",
                K::Transform => "translate(25%, -2px) rotate(45deg)",
                K::TransformOrigin => "bottom left",
                K::Filter => "blur(1px) grayscale(50%)",
            }
            .into()
        }
        PropertySpecifiedValueKind::BorderWidth => {
            if valid_bias {
                cursor
                    .choose_str(&["thin", "medium", "thick", "2px"])
                    .into()
            } else {
                cursor.choose_str(&["-1px", "2%", "slender"]).into()
            }
        }
        PropertySpecifiedValueKind::AdvancedLayout(kind) => {
            use crate::values::AdvancedLayoutValueKind as K;
            if !valid_bias {
                return cursor
                    .choose_str(&[
                        "@",
                        "-1px",
                        "revert-layer",
                        "repeat(0, auto)",
                        "initial initial",
                    ])
                    .into();
            }
            match kind {
                K::FlexDirection => "column-reverse",
                K::FlexWrap => "wrap-reverse",
                K::FlexFactor => ".25",
                K::FlexBasis => "12.5%",
                K::ItemAlignment => "safe center",
                K::ContentAlignment => "space-between",
                K::Gap => "12%",
                K::Order => "-2",
                K::GridTracks => "1fr minmax(auto, 2fr) fit-content(30px)",
                K::GridAreas => r#""head head" "nav body""#,
                K::GridAutoFlow => "dense column",
                K::GridLine => "span 2 Main",
                K::TableLayout => "fixed",
                K::BorderCollapse => "collapse",
                K::BorderSpacing => "2px 6px",
                K::CaptionSide => "bottom",
                K::EmptyCells => "hide",
                K::ColumnCount => "3",
                K::ColumnWidth => "180px",
                K::ColumnFill => "auto",
                K::ColumnRuleWidth => "thick",
                K::ColumnRuleStyle => "dashed",
                K::ColumnRuleColor => "currentcolor",
            }
            .into()
        }

        PropertySpecifiedValueKind::BorderStyleKeyword => {
            if valid_bias {
                cursor
                    .choose_str(&["none", "solid", "dashed", "hidden"])
                    .to_string()
            } else {
                cursor
                    .choose_str(&["auto", "solid none", "5px", "bogus"])
                    .to_string()
            }
        }
        PropertySpecifiedValueKind::OutlineStyleKeyword => {
            if valid_bias {
                cursor
                    .choose_str(&["none", "solid", "dashed", "hidden"])
                    .to_string()
            } else {
                cursor
                    .choose_str(&["auto", "dashed", "dotted", "double", "bogus"])
                    .to_string()
            }
        }
        PropertySpecifiedValueKind::TextDecorationLineKeyword => {
            let cases: &[&str] = if valid_bias {
                &["none", "underline", "blink", "overline line-through"]
            } else {
                &["none underline", "underline underline", "unknown"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextDecorationColor => {
            let cases: &[&str] = if valid_bias {
                &["currentcolor", "red", "#0f0"]
            } else {
                &["invalid", "2px"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextDecorationStyle => {
            let cases: &[&str] = if valid_bias {
                &["solid", "double"]
            } else {
                &["none", "invalid"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextDecorationThickness => {
            let cases: &[&str] = if valid_bias {
                &["auto", "from-font", "2px", "10%"]
            } else {
                &["-2px", "-10%", "none"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextUnderlinePosition => {
            let cases: &[&str] = if valid_bias {
                &["auto", "from-font", "under"]
            } else {
                &["left", "under auto"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::FontFamily => {
            let cases: &[&str] = if valid_bias {
                &["serif", "Acme Sans, monospace", "\"serif\", serif"]
            } else {
                &["serif,", "serif, inherit", "\"Acme\" Sans", "12"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::FontStyle => {
            let cases: &[&str] = if valid_bias {
                &["normal", "italic", "oblique"]
            } else {
                &["500", "italic oblique", "wavy"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::FontWeight => {
            let cases: &[&str] = if valid_bias {
                &["normal", "bold", "525.5", "1000"]
            } else {
                &["0", "1001", "500px", "bold 700"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::LineHeight => {
            let cases: &[&str] = if valid_bias {
                &["normal", "0", "1.5", "150%", "24px"]
            } else {
                &["-1", "-5%", "1e90", "20px 2"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::OverflowWrap => {
            let cases: &[&str] = if valid_bias {
                &["normal", "anywhere", "break-word"]
            } else {
                &["break-all", "normal anywhere"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::VerticalAlign => {
            let cases: &[&str] = if valid_bias {
                &["baseline", "top", "bottom"]
            } else {
                &["middle", "12px", "top bottom"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextAlign => {
            let cases: &[&str] = if valid_bias {
                &["start", "end", "right", "center", "justify"]
            } else {
                &["top", "center right"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::TextTransform => {
            let cases: &[&str] = if valid_bias {
                &["none", "capitalize", "uppercase", "lowercase"]
            } else {
                &["capitalize lowercase", "24px"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::WhiteSpace => {
            let cases: &[&str] = if valid_bias {
                &[
                    "normal",
                    "nowrap",
                    "pre",
                    "pre-wrap",
                    "pre-line",
                    "break-spaces",
                ]
            } else {
                &["wrap-pre", "pre nowrap"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::WordBreak => {
            let cases: &[&str] = if valid_bias {
                &["normal", "break-all", "keep-all", "break-word"]
            } else {
                &["anywhere", "12px"]
            };
            cursor.choose_str(cases).to_string()
        }
        PropertySpecifiedValueKind::Color => {
            if valid_bias {
                cursor.choose_str(&COLOR_VALUES[..4]).to_string()
            } else {
                cursor.choose_str(&COLOR_VALUES[3..]).to_string()
            }
        }
        PropertySpecifiedValueKind::DisplayKeyword => {
            if valid_bias {
                cursor.choose_str(&DISPLAY_VALUES[..5]).to_string()
            } else {
                cursor.choose_str(&DISPLAY_VALUES[4..]).to_string()
            }
        }
        PropertySpecifiedValueKind::OverflowKeyword => {
            if valid_bias {
                cursor.choose_str(&OVERFLOW_VALUES[..5]).to_string()
            } else {
                cursor.choose_str(&OVERFLOW_VALUES[5..]).to_string()
            }
        }
        PropertySpecifiedValueKind::PositionKeyword => {
            if valid_bias {
                cursor.choose_str(&POSITION_VALUES[..5]).to_string()
            } else {
                cursor.choose_str(&POSITION_VALUES[5..]).to_string()
            }
        }
        PropertySpecifiedValueKind::FloatKeyword => {
            if valid_bias {
                cursor.choose_str(&["none", "left", "right"]).to_string()
            } else {
                cursor.choose_str(&["both", "inline-start"]).to_string()
            }
        }
        PropertySpecifiedValueKind::ClearKeyword => {
            if valid_bias {
                cursor
                    .choose_str(&["none", "left", "right", "both"])
                    .to_string()
            } else {
                cursor.choose_str(&["auto", "inline-end"]).to_string()
            }
        }
        PropertySpecifiedValueKind::BreakBetweenKeyword => {
            if valid_bias {
                cursor
                    .choose_str(&[
                        "auto",
                        "avoid",
                        "avoid-page",
                        "page",
                        "left",
                        "right",
                        "recto",
                        "verso",
                        "avoid-column",
                        "column",
                    ])
                    .to_string()
            } else {
                cursor.choose_str(&["region", "always"]).to_string()
            }
        }
        PropertySpecifiedValueKind::BreakInsideKeyword => {
            if valid_bias {
                cursor
                    .choose_str(&["auto", "avoid", "avoid-page", "avoid-column"])
                    .to_string()
            } else {
                cursor.choose_str(&["page", "avoid-region"]).to_string()
            }
        }
        PropertySpecifiedValueKind::ZIndex => {
            if valid_bias {
                cursor
                    .choose_str(&["auto", "0", "1", "-1", "12"])
                    .to_string()
            } else {
                cursor
                    .choose_str(&["1.5", "1px", "top", "auto auto"])
                    .to_string()
            }
        }
        PropertySpecifiedValueKind::Length => absolute_length_value(
            cursor,
            property.metadata().length_sign == PropertyLengthSignPolicy::AllowNegative,
        ),
        PropertySpecifiedValueKind::LengthPercentageOrAuto => {
            if valid_bias && cursor.next_bool() {
                "auto".to_string()
            } else if valid_bias {
                length_percentage_value(
                    cursor,
                    property.metadata().length_sign == PropertyLengthSignPolicy::AllowNegative,
                )
            } else {
                cursor
                    .choose_str(&["1em", "1e39px", "-1px", "bogus"])
                    .to_string()
            }
        }
        PropertySpecifiedValueKind::LengthPercentageOrNone => {
            if valid_bias && cursor.next_bool() {
                "none".to_string()
            } else if valid_bias {
                length_percentage_value(
                    cursor,
                    property.metadata().length_sign == PropertyLengthSignPolicy::AllowNegative,
                )
            } else {
                cursor
                    .choose_str(&["1em", "1e39px", "-1px", "bogus"])
                    .to_string()
            }
        }
    }
}

fn length_percentage_value(cursor: &mut ByteCursor<'_>, allow_negative: bool) -> String {
    if cursor.next_bool() {
        return absolute_length_value(cursor, allow_negative);
    }

    let value = if allow_negative {
        cursor.choose_str(&["0%", "12.5%", "-5%", "100%"])
    } else {
        cursor.choose_str(&["0%", "12.5%", "50%", "100%"])
    };
    value.to_string()
}

fn absolute_length_value(cursor: &mut ByteCursor<'_>, allow_negative: bool) -> String {
    let magnitude = 1 + cursor.next_usize(64);

    match cursor.choose_index(4) {
        0 => format!("{magnitude}px"),
        1 if allow_negative => format!("-{magnitude}px"),
        1 => "0".to_string(),
        2 => "1em".to_string(),
        _ => "1e39px".to_string(),
    }
}

fn supported_absolute_length_value(cursor: &mut ByteCursor<'_>, allow_negative: bool) -> String {
    let magnitude = 1 + cursor.next_usize(64);

    match cursor.choose_index(3) {
        0 => format!("{magnitude}px"),
        1 if allow_negative => format!("-{magnitude}px"),
        1 => "0".to_string(),
        _ => format!("{}px", magnitude / 2 + 1),
    }
}

fn supported_auto_length_value(cursor: &mut ByteCursor<'_>) -> String {
    if cursor.next_bool() {
        "auto".to_string()
    } else {
        supported_absolute_length_value(cursor, false)
    }
}

fn supported_none_length_value(cursor: &mut ByteCursor<'_>) -> String {
    if cursor.next_bool() {
        "none".to_string()
    } else {
        supported_absolute_length_value(cursor, false)
    }
}
