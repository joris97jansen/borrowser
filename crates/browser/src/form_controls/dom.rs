use html::{Node, internal::InputKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputControlType {
    Text,
    Checkbox,
    Radio,
    Other,
}

pub fn input_control_type(node: &Node) -> InputControlType {
    if !node
        .element()
        .is_some_and(|element| element.expanded_name().is_html("input"))
    {
        return InputControlType::Other;
    }
    match InputKind::from_type_attribute(node.attr("type")) {
        InputKind::Text => InputControlType::Text,
        InputKind::Checkbox => InputControlType::Checkbox,
        InputKind::Radio => InputControlType::Radio,
        _ => InputControlType::Other,
    }
}
