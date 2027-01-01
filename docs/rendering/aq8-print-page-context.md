# AQ8 print page context and authored page rules (#1213)

## Supplied print facts

Browser owns the active rendering target and the document-local environment
generation. The Tab calls `prepare_screen_environment` before ordinary frames
and owns responsive image reconciliation. An internal caller can establish Print
on the same document through `PageState::update_frame_environment` before
Style preparation. Existing stylesheet sources and their ordering are retained
through the switch and on return to Screen.

A print target carries an optional pair of validated CSS-pixel page-box
dimensions and an independently optional tuple of four finite signed CSS-pixel
margins in top, right, bottom and left order. Supplied zero and unavailable are
distinct. CSS evaluates type-only
`print` even without a supplied box. `screen` does not match in Print and
`all` matches both targets. Print size features and media orientation use the
supplied box. A square is portrait. Margins do not enter this media projection.
Printer resolution remains unavailable. Classic viewport units retain their
print fallback pending a first-page-area basis in CSS. HTML stylesheet media
attributes keep the AJ8 eligibility rules.

Changed medium, box or margins advance the environment generation and request
document Layout and Paint. A margin-only change preserves the CSS media
projection and can reuse settled Style. Identical facts preserve the generation
and outstanding work. Existing styles and artifacts must pass their
compatibility and frame publication checks.

## Authored page rules

CSS interprets a closed, unqualified, top-level `@page` rule. Items retain
source spans and source order, including repeated declarations. Normalized
numbers are CSS px. Supported trailing `!important` annotations, including
ASCII-case variants and escaped identifiers such as `!\69mportant`, retain
source spans as authored priority.

| Declaration | Supported subset |
| --- | --- |
| `size` | `auto`, `portrait`, `landscape`, `A4`, `letter`, or one of those paper keywords combined with an orientation in either order. Also accepts one or two absolute nonnegative lengths. One length is square and two are width then height. |
| `margin` | One to four signed absolute lengths in physical side order. The entire shorthand is a single item. |
| `margin-top`, `margin-right`, `margin-bottom`, `margin-left` | One signed absolute length for the given side. |

Absolute lengths support `px`, `in`, `cm`, `mm`, `Q`, `pt` and `pc`,
plus exact unitless zero. The authored coefficient and converted CSS pixels
must be finite `f64` values. Nonzero numbers that underflow to zero are outside
the subset. Unsupported units, percentages, auto margins, functions and other
properties leave the entire declaration inert.

Nonempty page selectors are deferred, including named pages, pseudo-pages and
selector lists. Page rules inside a recognized media group are deferred for
conditional placement. Within a page body, an at-rule ends at its outer
semicolon, curly block or page end. A discarded qualified rule also ends at
its outer curly block. Other malformed statements stay together through the
outer semicolon or page end, even if they contain a later identifier and
colon. A decoded custom-property name followed by a colon keeps its curly
components in the same inert declaration through the semicolon or page end.
Functions and nested blocks are opaque to these boundary checks. Spans omit
the separating semicolon and include the closing brace of an ignored block.
A following valid declaration resumes at the next statement. These boundaries
follow [CSS Syntax 3 mixed block recovery](https://www.w3.org/TR/2026/CRD-css-syntax-3-20261001/#consume-block-contents)
and the [page-rule grammar](https://www.w3.org/TR/css-page-3/#page-rule-grammar).
An authored URL inside a skipped margin box remains a passive occurrence.

Each parsed or ignored page statement charges once against the per-rule
declaration limit. Trivia, empty separators and nested components carry no
separate charge. Exactly the cap succeeds. Overflow discards the page's partial
typed items and exposes a local deferral. The preserved at-rule, stylesheet
completion and neighboring ordinary and media rules remain available.
Stylesheet-wide parser limits and invariant failures still govern attachment
and prevent publication of partial typed page data.

## Ownership and diagnostics

Authored declarations and supplied target facts have separate owners. Authored
size, orientation and margins remain available as typed CSS data for a future
page cascade. They do not change the supplied query box, element styles or
resource requests. The physical sheet, the CSS page box and the margin-reduced
page area serve different roles. Layout will own used page geometry and
fragmentation. [AQ9](aq9-single-page-print-output.md) derives a single used
page area from supplied facts and passes it to Paint.

The internal CSS model v2 snapshot includes typed page items and ignored or
deferred reasons. The AF5 v3 element rule collection labels page rules
`skipped-at-page`. Passive stylesheet observations use `page-rule`. The
Browser retained v2 snapshot reports print basis, measured orientation, box
and supplied margins, including unavailable fields. These observations carry
no rendering authority.

Author page cascade and defaults, selection of named or pseudo-pages,
margin-box execution, post-layout `page-orientation`, multi-page pagination,
print UI and export remain deferred.

The page model and ownership follow the applicable references in
[AQ1](aq1-responsive-rendering-contract.md#layout-and-print) and
[AQ2](aq2-rendering-environment.md). The supported subset above is the
engine contract.
