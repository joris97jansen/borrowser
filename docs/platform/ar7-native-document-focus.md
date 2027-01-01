# AR7 native document focus

[AR7 (#1223)](https://github.com/joris97jansen/borrowser/issues/1223) implements
one ordinary document focus scope for the static renderer. The
[AR1 ownership contract](ar1-forms-inputs-focus-native-interaction-contract.md)
governs the HTML, Browser, CSS, Layout and Paint boundaries.

## Eligibility and order

Browser builds a focus index from the committed document in tree order.
The index consumes current computed `display` and
[AR6 effective disabledness](ar6-form-labels-and-fieldsets.md). It updates
on DOM publication and relevant computed-style changes. A focusable area
is anchored to a document-local node. Pending and same-document navigation
preserve focus. Document replacement resets the index and active element.
Direct targets are bound to their committed revision. Changes in eligibility
retire the current target before the next screen frame or focus command.

Enabled text inputs, textareas, checkboxes, radios, number inputs, buttons,
selects and HTML anchors with `href` are default stops. Readonly text controls
remain focusable and keep AR4's editing restrictions. Other HTML elements
can opt in with `tabindex`. Disabled controls, hidden inputs, unsupported
input states, options, foreign elements, inert subtrees, and elements in
computed `display: none` subtrees are excluded. The UA stylesheet supplies
the default `display: none` for `[hidden]`, datalist, and template hosts.
Author CSS can override those defaults. Template contents remain outside
the ordinary document tree. Each supported radio is a stop in this scope.

HTML parses `tabindex` using the integer prefix, including leading ASCII
whitespace and an optional sign. Values outside the signed 32-bit range
use the same fallback as parse errors. The default eligibility applies
when a value is missing or fails parsing. Positive values are ordered
ascending, with ties in tree order. Zero and default stops follow in
tree order. A negative value permits direct focus and omits the element
from the sequential order.

Internal forward and backward commands and page Tab and Shift+Tab
enter at the first and last stops respectively. Endpoints wrap within
the document. From a directly focused negative target, the starting point
is its tree position and the nearest sequential stop in the given direction
wins. The GFX bridge preserves keyboard-event order across a Tab key and
uses egui's keyboard focus to respect browser chrome.

Autofocus runs once after successful parser completion and stylesheet
settlement, on a screen frame. It picks the first eligible marked element
in tree order, including a direct-only target. An earlier focus transition
takes priority. Pending documents can receive explicit focus as soon as
their DOM is committed.

The relevant standards are the HTML Living Standard (1 January 2027)
([signed integers §2.3.4.1](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#signed-integers),
[focus §6.6](https://html.spec.whatwg.org/multipage/interaction.html#focus),
[autofocus §6.6.7](https://html.spec.whatwg.org/multipage/interaction.html#the-autofocus-attribute),
and [hidden element rendering §15.3.1](https://html.spec.whatwg.org/multipage/rendering.html#hidden-elements)).

## Rendering and diagnostics

Browser owns the active element and navigation policy. GFX routes key
and pointer input, maintains the toolkit focus bridge, and synchronizes
text control caret and selection. Paint receives the active element through
the existing control-presentation input. A transition requests retained
viewport paint through `InputStateChanged`. The current CSS selector subset
has no focus-dependent rules, so a focus-only transition can reuse style
and layout. [AR8 (#1224)](https://github.com/joris97jansen/borrowser/issues/1224)
owns CSS `:focus` integration and its Style invalidation, as well as new
focus ring rendering.

The internal focus snapshot includes the active node, last movement reason,
candidate rows in tree order, zero-based tab positions, and exclusion reasons.
Snapshots read the last reconciled index and use document-local node numbers
and a caller-provided row limit.

The AR7 scope defers focus events and DOM focus APIs, nested focus scopes,
platform-dependent radio grouping and UA-chrome traversal at the ends of the
document, focus-driven scrolling, label or generic element pointer focus,
keyboard link/button/select activation, fragment target precedence for autofocus,
`hidden=until-found` reveal behavior, and focus visibility rules beyond the
supported display inputs. Existing control and link pointer
activation routes remain separately scoped.
