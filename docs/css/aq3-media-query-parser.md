# AQ3 media query parser (#1208)

AQ3 adds a CSS-owned typed media query list. It parses standalone input and
attaches one typed result to each engine-model `@media` rule while retaining the
original prelude. Attached spans refer to the enclosing stylesheet input;
standalone results own their separate input. Evaluation and rule activation are
inactive until later AQ work. This follows the [AQ1 responsive contract](../rendering/aq1-responsive-rendering-contract.md).

## Supported syntax

- Comma-separated lists are OR lists. Each member keeps source order and span.
- Media types `all`, `screen`, and `print` are typed. A valid unrecognized type
  is retained distinctly.
- A media type may have `not` or `only` and an `and` chain of parenthesized
  features. `not screen and (...)` negates the whole chain. Parenthesized
  condition-level `not` is supported; an ungrouped `not` mixed with `and` is
  invalid.
- Width and height support Boolean presence and exact, min, and max forms.
  Lengths use nonnegative finite `px` or unitless zero. Width comparison and
  two-sided range forms are typed for the supported bounds. One-sided width
  comparisons accept either `width < 600px` or `600px > width` order. Other
  recognized CSS length units are deferred after numeric validation; unknown
  units and negative or nonfinite values are malformed.
- Orientation supports `portrait` and `landscape`. Aspect ratio supports two
  nonnegative finite numbers with a positive denominator. Resolution accepts
  positive finite `dppx`, `dpi`, and `dpcm`. Color supports Boolean presence
  and a nonnegative integer bit depth.
  Valid color bit depths beyond the typed `u32` range are deferred, while
  negative and noninteger values are malformed.

Bare Boolean `(orientation)` and `(aspect-ratio)` are valid but deferred by
this parser subset. Their negated forms stay deferred; they are never treated
as malformed or reduced to a Boolean false that could activate a rule.

The representation is parse-only. It does not expose a matching result or
activate stylesheet rules. No viewport units, browser UI media APIs, print
layout or environment-driven invalidation are claimed here.

## Failure and fallback

An empty list has no members in the AST and matches when later evaluated, per
AQ1. A malformed member is diagnosed and recovered as `not all`, preserving valid
comma neighbors. Commas nested inside a component do not split the list. An
unclosed parenthesis, unmatched closing token, bad string or URL token, resource
limit or invalid numeric value cannot produce an active typed feature, even when
diagnostics are capped. Balanced general-enclosed forms such as `(10px)`,
`(vendor-feature value)`, `()`, `(not foo)`, `((width) junk)`, `(width:)` and
function forms remain deferred, including under negation. Recognized feature
forms with invalid values still recover as `not all`.
Unsupported named features include `hover`,
`pointer`, `prefers-*`, `update`, `scripting`, `dynamic-range` and `grid`.
Other unknown features and valid deferred forms remain separate AST outcomes.
An unknown feature with an empty value, such as `(vendor-feature:)`, remains
unknown under negation; the optional general-enclosed value is not required.
The single-number aspect-ratio form is deferred pending broader ratio grammar
verification; the supported ratio form uses an explicit positive denominator.
Neither unsupported nor unknown features are reduced to Boolean false under
`not`.

Diagnostics have stable kinds and source spans. The internal debug snapshot
prints only source-relative offsets and typed nodes; it omits process-generated
input IDs. Debug snapshots are regression contracts, not public CSS APIs.
The [feature-gap tracker](../engine-feature-gap-tracker.md) records the current
parser-only boundary.

## Specification references and verification limit

The AQ1 contract cites Media Queries Level 4 §§2–6 for media types, conditions,
features and error recovery, and CSS Conditional Rules Level 3 §§2–3 for
`@media`. This issue implements the stated subset. Full external CSSWG text
was unavailable during intake and planning, so complete standards conformance
is not claimed.
