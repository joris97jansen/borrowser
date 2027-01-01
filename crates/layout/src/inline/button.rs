use html::{
    Node,
    internal::{ButtonKind, InputKind},
};

use super::dom_attrs::get_attr;

use crate::LayoutBox;

fn collect_text_content(node: &LayoutBox<'_, '_>, out: &mut String) {
    match node.node.node {
        Node::Text { text, .. } => out.push_str(text),
        Node::Element { .. }
        | Node::Document { .. }
        | Node::Comment { .. }
        | Node::ProcessingInstruction { .. }
        | Node::DocumentType { .. } => {
            for c in &node.children {
                collect_text_content(c, out);
            }
        }
    }
}

pub fn button_label_from_layout(lb: &LayoutBox<'_, '_>) -> String {
    let node = lb.node.node;
    if matches!(node, Node::Element { element } if element.expanded_name().is_html("input")) {
        let default_label = match InputKind::from_type_attribute(get_attr(node, "type")) {
            InputKind::Button(ButtonKind::Submit) => "Submit",
            InputKind::Button(ButtonKind::Reset) => "Reset",
            _ => "",
        };
        return get_attr(node, "value").unwrap_or(default_label).to_owned();
    }

    let mut s = String::new();
    collect_text_content(lb, &mut s);

    // Collapse whitespace a bit so sizing is stable.
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "Button".to_string()
    } else {
        collapsed
    }
}
