# AQ4 media query evaluation (#1209)

CSS evaluates the [AQ3 typed subset](aq3-media-query-parser.md#supported-syntax)
once per group during [AF5 collection](af5-stylesheet-rule-collection-source-order-contract.md#conditions-and-at-rules).
For example, with the following stylesheet a paragraph is red below 640 CSS
pixels, blue on a screen at or above 640, and black in print.

```css
p { color: red }
@media screen and (min-width: 640px) { p { color: blue } }
@media print { p { color: black } }
```

## Inputs and matching

Browser supplies a validated projection of the [AQ2 environment](../rendering/aq2-rendering-environment.md#environment-fields)
before Style preparation. Document mode remains an independent selector input.
Screen uses the outer viewport including scrollbars and effective DPR. Print
uses the optional page box. It has no supplied printer resolution. The normal
screen adapter has no measured color depth. CSS never infers missing facts
from client width, content height, the page area or device pixels.

Without an established environment, ordinary rules participate and all media
groups stay inactive with an `unestablished` reason. With established facts,
a complete empty list matches. Commas combine members by OR. Only true matches.
`all` matches either target. An unrecognized type is false and negatable.
`only` is transparent and `not` negates its entire retained operand. False
dominates conjunction. Unknown remains unknown under negation. For example,
on screen `not print and (vendor-feature)` matches because the conjunction
is false, while `not screen and (vendor-feature)` remains unknown.

Malformed members recover as `not all`, preserving valid comma neighbors.
Unknown and unsupported features and unavailable measurements have distinct
reasons. AQ3's opaque deferred expressions remain inactive even under negation.
CSS cannot infer the internal logic discarded by the parser. An incomplete
list fails before an empty or partially matching prefix can activate rules.

| Feature | Supported comparison |
| --- | --- |
| Width and height | Boolean nonzero, exact CSS px or zero, inclusive min and max. Width also accepts supported one-sided comparisons in either direction and two-sided ranges with independent endpoints. |
| Orientation | Height at least width is portrait, including a known square. |
| `aspect-ratio` | Compare width divided by height to the explicit numeric ratio. Zero width and positive height gives zero. Positive width and zero height cannot equal a finite ratio. At 0×0 the result is unknown. A positive authored ratio that underflows cannot equal zero width. |
| Resolution | Boolean or exact density. Compare in the authored unit using dppx, 96 dpi per dppx and 2.54 cm per inch for dpcm. |
| Color | Boolean or exact minimum bits per component. Zero is a known non-color result. Missing depth is unknown. |

Widen finite AQ2 measurements to `f64` and compare against AQ3 numbers directly.
No layout rounding or arbitrary tolerance is applied. The comparison reflects
the precision of the supplied measurements and the parsed numbers.

## Conditional collection

The model preserves the authored component block for passive URL observation.
A separate flat sequence of descendants shares the original stylesheet input,
token boundaries and parser budgets. Only recognized media blocks are entered.
A group without a block has no participating children. Recovery preserves
valid neighbors. A decoded identifier starting with `--` followed by a colon
starts a discarded declaration in a conditional rule list. Its complete
component values are skipped through the outer semicolon or enclosing boundary.
For example, in `--x: {} p { color:red }; p { width:1px }` only the second
paragraph rule survives. This adds no custom-property semantics.

Every enclosing media condition and the sheet must allow participation.
A matching group contributes children at its own position in source order.
Top-level raw indices remain stable. Descendant indices begin after the
top-level range and follow preorder across the sheet. Style positions count
all styles, including inactive or invalid styles, and exclude group containers.
Source IDs, sparse sheet order and declaration provenance retain their AF5
meanings. Only active supported selectors enter matching and declaration
classification. AF6 retains normal priority and AF9 indexes only active
selectors with supported declarations.

The original token and nesting limits apply throughout. Descendants share the
sheet rule and diagnostic limits. Public syntax statistics continue to count
top-level syntax. AQ3 caps each list at 128 levels and 4,096 nodes, subject to
tighter parser options. Collection defaults to at most 262,144 aggregate rules
and 1,048,576 media member and expression visits per document. Tighter rule
limits win. Resource, coordinate, reservation and structural failures propagate.
Browser excludes incomplete parses from eligible attachments.

## Retention and observation

A collection with eligible media blocks binds resolved, computed and AF9
artifacts to the exact optional projection, including initially inactive
branches. This deliberately recomputes conservatively when facts change.
Both incremental prefixes must independently be compatible before reuse.
Fixed styles remain reusable. The stylesheet identity and loaded parse survive
a target switch. Evaluation never initiates acquisition.

[AQ6](../rendering/aq2-rendering-environment.md#generation-and-invalidation)
uses rejected CSS compatibility to mark document Style dirty before the
frame. This reason is separate from the independent Layout and Paint effects
of a viewport or measurement change. Browser settles downstream work using
AD7 computed impact. The environment diagnostic records explicitly requested
Style and the actual artifact action. A failed attempt leaves incompatible
artifacts ineligible for publication.

The internal AF5 version 3 diagnostic shows the basis, measurements, bounded
query text, member and list results, reasons, source-relative spans, parent
indices and effective gates. Join source ID and raw index to the final rule
state and declaration records. A locally matching child can be suppressed by
an ancestor. Text truncation reports original byte counts. Record, storage
and serialization limits can fail the diagnostic without changing activation.
AF6 diagnostics receive the same facts. Passive at-rule labels describe syntax.

## Limits and standards

HTML sheet media attributes retain [AJ8 eligibility](../platform/aj8-ordered-static-stylesheet-set.md).
Nonblank values including explicit `all` remain deferred. Other at-rules,
broader AQ3 grammar, CSS nesting in style rules, viewport units in queries, general
responsive scheduling, pagination and JavaScript media
APIs remain outside this subset. Print is a supplied target, with no print UI.
[AQ7](../rendering/aq7-responsive-images.md) uses these query semantics for
picture media and source-size conditions.

The approved standards review on 20 December 2026 covered selected provisions
of Media Queries 4 (19 February 2026, §§2–6), CSS Values 4 (12 March 2024,
§§5.7, 6.2 and 7.4), CSS Syntax 3 (1 October 2026, §§5.5.3, 5.5.5 and 5.5.6),
Conditional Rules 3 (15 August 2024, §§2, 3 and 5) and Cascade 5 (13 January
2022, §§5 and 6.1). The unknown-measurement and 0×0 policies are local
fallbacks. The [AQ3 verification limits](aq3-media-query-parser.md#specification-references-and-verification-limit)
still apply. No complete grammar or cross-engine equivalence is claimed.

[Viewport declarations](aq5-viewport-units.md) have a separate eligibility
check even in an unconditional sheet or an inline-only document. Eligible
media groups retain their full environment check, including inactive groups.
