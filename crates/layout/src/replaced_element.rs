use html::{Node, internal::InputKind};

use crate::replaced::intrinsic::IntrinsicSize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageRole {
    Image,
    VideoPoster,
}

/// Layout-owned presentation data for an image-backed replaced element.
///
/// The source is resolved by Browser-owned resource integration while Layout
/// builds this handoff. Paint/GFX does not inspect DOM names or attributes, or
/// perform base-URL resolution, to recover this information.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImagePresentation {
    role: ImageRole,
    resolved_source: Option<String>,
    alternative_text: Option<String>,
}

impl ImagePresentation {
    pub fn is_video_poster(&self) -> bool {
        self.role == ImageRole::VideoPoster
    }

    pub fn resolved_source(&self) -> Option<&str> {
        self.resolved_source.as_deref()
    }

    pub fn alternative_text(&self) -> Option<&str> {
        self.alternative_text.as_deref()
    }
}

/// Layout-owned generated presentation data for an HTML text control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextControlPresentation {
    placeholder: Option<String>,
    mask_value: bool,
}

impl TextControlPresentation {
    pub fn masks_value(&self) -> bool {
        self.mask_value
    }

    pub fn placeholder(&self) -> Option<&str> {
        self.placeholder.as_deref()
    }
}

/// Typed DOM-to-layout presentation handoff for supported replaced elements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplacedElementPresentation {
    Image(ImagePresentation),
    TextControl(TextControlPresentation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacedKind {
    Img,
    InputText,
    TextArea,
    InputCheckbox,
    InputRadio,
    Button,
    Select,
}

/// Optional, host-provided info for replaced elements (e.g. decoded image sizes).
pub trait ReplacedElementInfoProvider {
    /// Obtain the Browser-selected source for this document-local owner and its
    /// exact stored `src` or `poster`. Equal authored values on different elements can have
    /// different selected URLs. Missing/failed associations stay unresolved;
    /// layout and paint never select a new base or repair the association.
    fn resolve_image_source(&self, _node_id: html::internal::Id, source: &str) -> Option<String>;

    /// The host can supply an accepted responsive selection even without a src.
    fn selected_image_source(
        &self,
        owner: html::internal::Id,
        authored: Option<&str>,
    ) -> Option<String> {
        authored.and_then(|source| self.resolve_image_source(owner, source))
    }

    /// Query by document-local owner even when the image has no drawable URL.
    fn intrinsic_for_img(&self, owner: html::internal::Id) -> Option<IntrinsicSize>;
}

/// Resolve the supported HTML attribute semantics needed by generated layout
/// and paint-facing metadata. Foreign lookalikes never reach this handoff.
pub(crate) fn replaced_element_presentation(
    node: &Node,
    kind: ReplacedKind,
    replaced_info: Option<&dyn ReplacedElementInfoProvider>,
) -> Option<ReplacedElementPresentation> {
    if !matches!(
        node,
        Node::Element { element } if element.namespace() == html::ElementNamespace::Html
    ) {
        return None;
    }
    match kind {
        ReplacedKind::Img => {
            let poster = matches!(node, Node::Element { element } if element.expanded_name().is_html("video"));
            let authored = exact_html_attribute(node, if poster { "poster" } else { "src" });
            let resolved_source = replaced_info
                .and_then(|provider| provider.selected_image_source(node.id(), authored));
            Some(ReplacedElementPresentation::Image(ImagePresentation {
                resolved_source,
                role: if poster {
                    ImageRole::VideoPoster
                } else {
                    ImageRole::Image
                },
                alternative_text: if poster {
                    None
                } else {
                    exact_html_attribute(node, "alt").map(str::to_owned)
                },
            }))
        }
        ReplacedKind::InputText | ReplacedKind::TextArea => Some(
            ReplacedElementPresentation::TextControl(TextControlPresentation {
                placeholder: exact_html_attribute(node, "placeholder").map(str::to_owned),
                mask_value: kind == ReplacedKind::InputText
                    && InputKind::from_type_attribute(exact_html_attribute(node, "type"))
                        == InputKind::Password,
            }),
        ),
        ReplacedKind::InputCheckbox
        | ReplacedKind::InputRadio
        | ReplacedKind::Button
        | ReplacedKind::Select => None,
    }
}

fn exact_html_attribute<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    let Node::Element { element } = node else {
        return None;
    };
    if element.namespace() != html::ElementNamespace::Html {
        return None;
    }
    element
        .attributes()
        .iter()
        .find(|attribute| {
            attribute.namespace() == html::AttributeNamespace::None
                && attribute.local_name().eq_ignore_ascii_case(name)
        })
        .map(html::ParserCreatedAttribute::value)
}

/// Classify replaced elements for layout purposes.
pub(crate) fn classify_replaced_kind(node: &Node) -> Option<ReplacedKind> {
    match node {
        Node::Element { element } => {
            if element.namespace() != html::ElementNamespace::Html {
                return None;
            }
            let name = element.name();
            if name.eq_ignore_ascii_case("img") || element.expanded_name().is_html("video") {
                return Some(ReplacedKind::Img);
            }

            if name.eq_ignore_ascii_case("input") {
                match InputKind::from_type_attribute(exact_html_attribute(node, "type")) {
                    kind if kind.is_text_control() => return Some(ReplacedKind::InputText),
                    InputKind::Checkbox => return Some(ReplacedKind::InputCheckbox),
                    InputKind::Radio => return Some(ReplacedKind::InputRadio),
                    InputKind::Button(_) => return Some(ReplacedKind::Button),
                    _ => {}
                }
            }

            if name.eq_ignore_ascii_case("textarea") {
                return Some(ReplacedKind::TextArea);
            }

            if html::internal::is_single_line_select(node) {
                return Some(ReplacedKind::Select);
            }

            if name.eq_ignore_ascii_case("button") {
                return Some(ReplacedKind::Button);
            }

            None
        }
        _ => None,
    }
}
