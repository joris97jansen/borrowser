# AR8 native state selectors and control rendering

[AR8 (#1224)](https://github.com/joris97jansen/borrowser/issues/1224)
connects committed no-JavaScript document interaction to CSS, Layout and Paint
under the [AR1 ownership contract](ar1-forms-inputs-focus-native-interaction-contract.md).

## CSS and invalidation

CSS parses the supported state pseudo-classes as subclass selectors with
specificity `(0,1,0)`. They participate in ordinary compounds, combinators,
selector lists and cascade. The selector DOM maps the candidate's CSS-local
identity back to its source node. Browser supplies a read-only view of the
document's native facts keyed by that node. CSS decides whether those facts
match. Match evaluation does not mutate controls, reconcile DOM, or access
Layout. Standalone callers can supply the same state provider explicitly.

- `:checked` reads live checkbox/radio checkedness and option selectedness,
  including implicit defaults, later picks, group updates and resets.
- `:enabled` and `:disabled` apply to supported control elements, fieldsets
  and optgroups. Control disabledness includes the first-legend exception.
  Options and optgroups reflect the supported select/optgroup relationships.
- `:focus` matches the active document element, including eligible
  non-controls. Native pointer and keyboard input, direct focus and autofocus
  use the same source of focus.
- `:required` and `:optional` apply where HTML discovery represents
  the required attribute. Inapplicable elements match neither.
- `:read-write` applies to mutable text-like inputs, number inputs and
  textarea. `:read-only` matches the remaining elements in the supported
  static document scope. Content editing is deferred.
- `:placeholder-shown` uses presence of the placeholder on a supported text
  control and the empty live value. A focused empty control can show its
  placeholder.
- `:valid` and `:invalid` use the HTML-owned missing-value check for
  textbox, search, telephone, password, textarea and checkbox. Disabled,
  readonly and datalist-descendant controls are barred. Other constraints,
  validity for other types, radio groups, selects, forms and fieldsets belong
  to [AR9 (#1225)](https://github.com/joris97jansen/borrowser/issues/1225).
  `:default`, `:focus-visible`, `:focus-within` and `::placeholder`
  remain outside the selector subset.

CSS records native dependencies in active selector lists with supported
declarations. DOM publications involving attributes or text conservatively
recompute Style when such dependencies are present. A state may depend on a
different element's attributes, such as a fieldset affecting its controls.
For live native updates Browser requests viewport paint and recomputes Style
if the participating sheets depend on live facts. The live restyle is
document-wide because a control can be a non-subject in a selector. The
computed-style comparison still determines whether Layout is reusable.
Viewport input is routed after the paint walk, so routed changes use the
existing follow-up frame. Focus reconciliation and autofocus also schedule
a follow-up when they change the active element.

Specification references are Selectors Level 4
[§9.3](https://www.w3.org/TR/2026/WD-selectors-4-20260122/#the-focus-pseudo)
and [§12](https://www.w3.org/TR/2026/WD-selectors-4-20260122/#input-pseudos),
and the HTML Living Standard
[§4.16](https://html.spec.whatwg.org/multipage/semantics-other.html#matching-html-elements-using-selectors)
and [§4.10.21](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#constraints)
as consulted on 1 January 2027.

## Layout and Paint

Layout uses its replaced-control geometry for textboxes, textarea, checkboxes,
radios and buttons. A single-line select gets an atomic face with a
font-relative default width, disclosure space and author size overrides.
The selected label does not affect intrinsic dimensions. Its option tree
is retained in HTML and supplies selector facts, while the closed face
takes the place of the ordinary option layout for the supported inline
outer displays. Block, flex and grid outer displays use the ordinary
content path. Changes to `size` and `multiple` invalidate retained geometry
when the DOM is published. Changes to reconciled control visuals, including
effective disabledness and selected captions, request Paint even when no
participating state selector depends on those facts.

Paint uses the existing live text and checkedness paths, including password
masking, and draws the selected option caption from Browser's live pick or
the structural default. HTML uses an authored nonempty option label when
present and otherwise collapses descendant text. Captions are capped at
1,024 UTF-8 bytes and clipped to the face. The default control faces expose
disabled and readonly fills and a screen-focus ring. Visible author
backgrounds and outlines take precedence over those corresponding defaults.
Print retains values and selected captions and omits the native focus ring.

The internal control rendering snapshot records CSS matches and the
paint-facing state in committed control order. It reports caption presence
with authored values, captions and password text redacted. Layout and paint
primitive snapshots identify the select face. Headless frame regressions
assert resulting geometry, glyphs, fills and retained invalidation.

The flat control faces have no platform-native theming, select popup or
select listbox UI, and no new number editor. Keyboard or internal activation
uses the existing AR5 control-command scope.
