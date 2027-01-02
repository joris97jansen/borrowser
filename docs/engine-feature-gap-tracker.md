# Engine Feature Gap Tracker

Status: living tracker

This is a small, non-normative checklist for visible engine gaps. Detailed
contracts live in the milestone docs under `docs/css/`, `docs/rendering/`,
`docs/html5/`, and `docs/platform/`.

Use this file to answer: "what major browser/CSS features are still missing?"

## Advanced Layout Systems

[Milestone AO is complete](rendering/ao12-advanced-layout-closeout.md)
for the static Flexbox, Grid, Table and Multi-Column foundations. Full CSS
layout compatibility remains open. The
[AO1 contract](rendering/ao1-advanced-layout-formatting-system-contracts.md)
defines phase ownership. The closeout maps the supported subsets to their
AG fixtures, snapshots and extension points.
[AO10](rendering/ao10-advanced-layout-integration.md) covers shared text and
replaced sizing, supported AN positioned references, column fragment output
and retained Layout and Paint invalidation and reuse. Flex static alignment,
positioned Grid areas, table-specific positioned references and column-aware
floats remain gaps.
[AO11](rendering/ao11-advanced-layout-paint.md) covers order-modified
Flex and Grid painting, static item stacking, table decorations, and solid
column rules. The AG fixtures assert selected layout geometry and the
internal snapshots exercise the paint handoff and retained replay.

[AO2](css/ao2-advanced-layout-properties.md) supplies typed Flexbox, Grid,
table and Multi-Column properties through the CSS registry and computed
style. The scoped value gaps include Grid line-name definitions,
automatic repeats, functional flex-basis sizing and additional length and
color functions.

Shared gaps include complete CSS fragmentation and paged media beyond scoped
column flow and [AQ single-page output](rendering/aq9-single-page-print-output.md),
CSS regions, container queries, CSS layout containment, scroll-driven layout,
dynamic JavaScript-driven layout mutation and layout APIs, layout worklets,
and browser-specific layout quirks beyond documented static behavior.

### Flexbox

[AO3](rendering/ao3-flex-formatting-inputs.md) collects generated in-flow
items for block and inline flex containers. The input model represents signed
`order`, all directions and wrap modes, axis-specific gap values, flex
factors and basis, and available min/max constraints. It records source
identity and excludes positioned children and whitespace-only text sequences.
[AO4](rendering/ao4-flex-sizing-and-alignment.md) resolves author flex bases
and factors, forms lines, and sizes and aligns rows and columns, including
reversals and axis-specific gaps. Its retained debug output records line
membership, flex distribution, alignment and final item rectangles.
Layout reuses the supported text and replaced sizing inputs. Paint
consumes the resulting Layout geometry.

#### Flexbox compatibility gaps

- shared baseline alignment, content-based automatic minimums and auto-margin distribution
- complete intrinsic sizing across directions and wrap modes, including wrapped-column cross contributions and intrinsic block-axis keywords
- full flex percentage definiteness, min/max heights and additional writing modes
- flex-specific absolute static positioning, order-modified pointer targeting and fragmentation
- item generation for `display: contents` and generated pseudo-elements

The Z-series Flexbox documents describe the original subset. The AO3 and
AO4 contracts describe current participation and geometry.

### Grid

[AO5](rendering/ao5-grid-placement.md) generates block and inline Grid
contexts and places direct generated in-flow items into logical areas.
It expands numeric explicit templates, supports sparse row and column
auto-placement, creates implicit tracks on either side, and exposes the
results in a retained Layout snapshot.

[AO6](rendering/ao6-grid-sizing.md) sizes explicit and implicit Grid tracks
using fixed, percentage, fractional and intrinsic bounds, resolves the scoped
spanning contributions and gutters, and lays out and aligns items against
their areas. The retained Grid snapshot exposes used tracks and item geometry.

#### Grid compatibility gaps

- named line definitions and named line and area placement, dense packing, and automatic repeats
- subgrid and masonry, mixed-function spanning redistribution, baseline sharing, auto margins,
  orthogonal writing modes, and block-dependent column remeasurement
- grid-area containing blocks for positioned children, order-modified pointer targeting and fragmentation
- item generation for `display: contents` and generated pseudo-elements

### Tables

[AO7](rendering/ao7-table-formatting-tree.md) generates wrappers, grids,
captions, row groups, rows, columns and cells from computed display. It applies
anonymous table box fix-up and retains source associations in Layout debug
output. HTML table display defaults participate in the cascade.

[AO8](rendering/ao8-table-layout.md) assigns slots and spans, computes fixed
and conservative auto widths from typed CSS and intrinsic content inputs, and
places columns, rows, cells and captions. It supports separated spacing,
cell baseline alignment and the existing overflow policy. The used layout
and its sizing decisions survive retained materialization.

#### Remaining table work

- collapsed border geometry and conflict resolution, column and overlapping
  table background layers, `empty-cells` and collapsed visibility
- percentage row and cell heights, row-group heights, full auto table sizing,
  outer inline-table baseline rules, table-specific positioning and fragmentation
- HTML table presentational hints and UA table metrics

### Multi-Column

[AO9](rendering/ao9-multi-column-layout.md) resolves used column dimensions,
places whole in-flow blocks and direct inline lines, and projects column
fragments, break decisions and rule geometry through Layout. The supported
single row provides scoped balancing, sequential fill and overflow columns.

#### Multi-Column compatibility gaps

- fragmentation within child blocks, column spanners, break propagation,
  avoidance, widows and orphans, and continuation across page areas
- column-aware floats and positioned fragmentation, multicol intrinsic sizing,
  other writing modes, overflow scrolling and pointer targeting of visible overflow
- drawing non-solid column-rule styles

## CSS Property Coverage

Current supported property set is intentionally small. Milestone AD is complete
only as a CSS value/property foundation milestone. It does not mean broad CSS
property coverage, selector conformance, cascade conformance, media queries,
custom properties, animations, layout behavior, paint behavior, or WPT-backed
CSS compatibility are complete.

Architecture and foundation status:

- AD1 defines the CSS-owned value/property architecture and subsystem
  boundaries for future property work; see
  `docs/css/ad1-css-value-property-ownership-architecture.md`.
- AD1 is architecture-only. It does not add broad property coverage, CSS-wide
  keyword support, shorthand support, registry-backed invalidation impact
  metadata, or new Browser/runtime impact APIs.
- AD2 adds the CSS-owned typed core value model foundation for the current
  supported property parsing subset; see
  `docs/css/ad2-typed-core-css-value-model.md`.
- AD2 does not add broad CSS Values and Units coverage, new property families,
  URL/resource loading, broad function support, CSS-wide keywords, shorthands,
  or invalidation impact classification.
- AD3 adds shared CSS-wide keyword handling for supported properties; see
  `docs/css/ad3-css-wide-keyword-handling.md`. `initial`, `inherit`, and
  `unset` are supported through cascade winner selection and CSS-owned
  resolved-style materialization. `revert` and `revert-layer` are recognized
  but unsupported until cascade origin/layer support exists.
- AD4 formalizes the CSS-owned supported longhand registry and metadata model;
  see `docs/css/ad4-css-property-registry-longhand-metadata.md`. Supported
  longhands now expose explicit registry metadata and deterministic metadata
  debug output. AD4 does not add broad property coverage, shorthand support,
  or the full AD7 invalidation taxonomy.
- AD5 defines the specified-value and computed-value boundaries for every
  currently supported longhand; see
  `docs/css/ad5-specified-computed-value-boundaries.md`. The boundary
  inventory is registry-derived and deterministic, and representative tests
  cover specified-to-computed conversion, initial values, and inherited values.
  AD5 does not add used-value resolution, actual-value resolution,
  layout-dependent percentage resolution, shorthand expansion, or broader CSS
  property coverage.
- AD6 adds a CSS-owned shorthand expansion foundation and the narrow
  `outline` shorthand subset; see
  `docs/css/ad6-shorthand-expansion-foundation.md`. Expanded longhands flow
  through the existing longhand registry, specified-value parser, CSS-wide
  keyword handling, computed-value normalization, and invalidation metadata.
  Broad shorthand coverage remains missing.
- AD7 replaces the old two-bucket longhand impact hook with CSS-owned
  composable invalidation impact flags for currently supported longhands; see
  `docs/css/ad7-css-owned-invalidation-impact-classification.md`.
  Browser/runtime consumes a narrow CSS-owned projection for retained dirty
  state and work planning without owning CSS property semantics.
- AD8 adds deterministic declaration-list parsing and diagnostics coverage for
  declaration classification; see
  `docs/css/ad8-deterministic-declaration-parsing-diagnostics.md`. Inline
  style attributes now use the model declaration-list parser instead of a
  synthetic stylesheet wrapper. Unsupported standard properties remain generic
  unsupported declarations unless future issues add real supported property or
  shorthand contracts.
- AD9 adds deterministic CSS-owned property coverage and metadata debug
  snapshots for the current supported subset; see
  `docs/css/ad9-css-property-coverage-metadata-debug-snapshots.md`. The
  snapshots expose current longhand coverage, registry metadata, representative
  value parsing, supported shorthand registration and expansion, and
  invalidation classification. AD9 does not add broad property coverage or new
  CSS semantics.
- AD10 closes Milestone AD as a CSS value/property foundation milestone; see
  `docs/css/ad10-css-value-property-foundation-closeout.md`. The closeout
  summarizes the value model, property registry, CSS-wide keyword support,
  specified/computed boundaries, shorthand foundation, invalidation
  classification, declaration parsing, unsupported behavior, and future
  extension points. AD10 does not add or imply broad CSS property coverage.

Milestone AF foundation status:

- AF10 closes Milestone AF as a selector, specificity, cascade, inheritance,
  computed-style, and selector-dependency foundation for the documented
  supported subset; see
  `docs/css/af10-selector-cascade-computed-style-conformance-closeout.md`.
  The central evidence index at `crates/css/tests/fixtures/README.md` maps the
  authoritative semantic tests, versioned debug snapshots, bounded
  diagnostics, AE parser-backed representative documents, and Browser render
  handoff tests. AF10 adds no CSS semantics and does not claim broad selector,
  property, media-query, custom-property, animation, CSSOM, JavaScript API, or
  WPT conformance.

- AF8 closes the computed-style document artifact and downstream authority
  boundary for the supported property subset; see
  `docs/css/af8-computed-style-document-artifact-contract.md`.
  `ComputedDocumentStyle` is the authoritative CSS-owned per-element artifact;
  canonical initial construction derives every value from AD4 metadata through
  `ComputedValue::from_initial(...)` and `ComputedStyleBuilder`, and Browser
  retains resolved/computed artifacts without owning CSS semantics. Structured
  `StyledNode` output feeds Layout, percentages that need a layout basis remain
  typed computed inputs, and Paint trusts Layout box generation rather than
  suppressing HTML tag names. Browser's explicit UA-origin stylesheet owns the
  currently supported HTML display defaults and author declarations may
  override them through cascade. AF8 does not claim complete CSS properties,
  selectors, units, used values, CSSOM, `getComputedStyle()`, JavaScript-facing
  style APIs, custom properties, animations, transitions, or general style
  sharing.

- AF7 implements total specified-value/defaulting source resolution after AF6
  sparse winner selection; see
  `docs/css/af7-specified-value-defaulting-source-resolution.md`. Every AD4
  longhand receives one winner, symbolic inherited source, initial fallback, or
  supported CSS-wide resolution. The authoritative classifier receives typed
  immediate-parent presence rather than parent resolved contents; top-down
  computed materialization remains responsible for transferring the immediate
  parent's computed value. Full, incremental, isolated-subtree, and diagnostic
  paths share this contract. `revert` and `revert-layer` remain
  recognized-but-unsupported non-candidates. AF7 does not add attached-subtree
  recomputation, a duplicate specified-style tree, broad property coverage, or
  later AF computed-style closure work.

- AF9 adds an owned, immutable CSS selector/cascade dependency artifact; see
  `docs/css/af9-selector-cascade-invalidation-dependencies.md`. It extracts
  only AF5 active rules with supported declaration candidates, preserves keyed
  type/ID/class/attribute-predicate/static-structural/relationship groups with
  binary-search lookup plus composed paths to the rightmost subject, and
  uses borrowed, lazily tokenized mutation candidates with allocation-free
  Quirks folding rather than per-token owned strings. It degrades typed construction failures to
  conservative metadata unavailability. Browser retains the opaque artifact
  under document identity plus the existing stylesheet generation and passes
  bounded committed old/final attribute/text facts captured directly from
  committed and staged `DomStore` arenas back to CSS. Relevant
  selector, inline-style, and `:empty` transitions map to the existing suffix
  executor; irrelevant transitions may avoid Style work; structural changes
  remain full. AD7 remains downstream of computed-style comparison. AF9 does
  not add stable source-identity retained style entries, transactional topology
  deltas, dependency-directed structural restyle, per-node dependency graphs,
  new selector syntax, or targeted Layout/Paint execution; those structural
  execution foundations remain Milestone AG scope.

- AF6 implements the supported CSS Cascade Level 5 priority and sparse winner
  boundary; see
  `docs/css/af6-cascade-ordering-winner-selection-contract.md`. Inline style is
  a typed element-attached author declaration, candidate identity and exact
  priority collisions are checked invariants, and production uses borrowed
  candidates plus one reusable AD4-registry-sized property accumulator. The
  checked budget is derived once per style execution, cascade failures
  propagate through full/incremental/computed/Browser paths, and a bounded
  versioned candidate/winner diagnostic shares production semantics, retains
  its authoritative bounded serialization, accounts all live diagnostic heap
  capacity, grows candidate/winner records through explicit checked amortized
  targets rather than per-record exact reservations, and finalizes IDs through
  indexed remapping rather than quadratic scans. `@layer`
  and CSS `@scope` now have explicit deferred skip states and never flatten
  nested rules. The historical HTML `<style scoped>` attribute remains ignored
  and its contents are ordinary global author CSS; it does not create CSS
  `@scope`. Layers, rollback, scope proximity, Shadow DOM encapsulation,
  animations, transitions, presentational hints, and runtime user stylesheet
  management remain unsupported. AF7 now owns inheritance/default fill and
  CSS-wide keyword interpretation after winning; computed materialization
  remains a separate downstream stage rather than AF6 winner semantics.

- AF5 implements one fallible immutable CSS-owned rule collection per style
  execution; see
  `docs/css/af5-stylesheet-rule-collection-source-order-contract.md`.
  Browser now supplies currently supported discovered and available parsed
  stylesheet input with opaque source IDs and sparse document order, while CSS
  preclassifies active stylesheet
  declarations once, retains typed inactive/skipped rules, borrows declarations
  for matched elements, and preserves the exact AF4 match outcome. The opaque
  pre-winner diagnostic includes bounded declaration property/value state and
  stable error labels. Media is metadata rather than slot identity, so a
  media-only change preserves the current loaded source while invalidating
  style. Missing, empty and ASCII-whitespace-only stylesheet `media` attributes
  are active. Other attribute values remain deferred. AQ4 activates the supported
  internal `@media` subset. Complete HTML stylesheet-set processing remains AJ work.

- AF1 defines the CSS-owned selector, cascade, computed-style, and style-input
  invalidation architecture contract; see
  `docs/css/af1-selector-cascade-computed-style-architecture-contract.md`.
  The current supported path has deterministic selector/cascade/computed-style
  ownership and an opaque CSS-owned conservative suffix/full invalidation plan
  consumed by Browser/runtime. AF1 does not claim full selector coverage,
  media-query evaluation, custom properties, animations, transitions, CSSOM,
  `getComputedStyle()`, or JavaScript-facing style mutation.
- AF4e supplies the neutral publication/opaque plan boundary for the complete
  supported AF4 subset. AF9 now supplies keyed CSS-owned dependency extraction
  and conservative no-op/suffix/full classification. Identity-directed
  structural execution and per-node dependency graphs remain future work;
  Browser/runtime still does not learn selector semantics.
- AF2 completes the existing Milestone P selector AST/parser foundation and
  adds CSS-owned selector diagnostic normalization plus model-boundary
  projection into the shared syntax diagnostic transport. AF2 does not claim
  broad selector coverage, tree-structural pseudo-class or pseudo-element support, namespace
  selectors, selector matching conformance, selector dependency invalidation,
  media queries, custom properties, animations, transitions, CSSOM,
  `getComputedStyle()`, or JavaScript-facing style mutation; see
  `docs/css/af2-selector-ast-and-parser.md`.
- AF4a propagates parser-selected document-mode readiness through atomic
  runtime publication and Browser retention into CSS's explicit immutable
  `SelectorMatchingEnvironment`, including environment-safe resolved/computed
  artifact reuse. AF4a itself did not implement quirks-mode ID/class
  comparison; AF4c now consumes the environment for that behavior. Complete
  historical DOCTYPE classification remains deferred.
- AF4b hardens CSS's selector-DOM query boundary over parser-created DOM; see
  `docs/css/af4b-selector-dom-query-contract.md`. Authoritative document
  construction is explicit and fallible, actual document-element identity is
  stored, nested and ambiguous-document structures are typed failures,
  previous/next element siblings skip non-elements, ordinary direct element
  and exact text facts are available, template-associated fragments remain
  outside host children, and attributes are exposed as ordered neutral facts
  interpreted by CSS. Selector IDs remain distinct from DOM/patch/retained
  identities, and build errors propagate through cascade, computed style, and
  Browser/runtime debug paths.
- AF4b was foundation work only and did not itself implement `:root`, `:empty`,
  child-position pseudo-classes, new selector parsing/specificity, selector
  invalidation expansion, Layout/Paint behavior, JavaScript DOM mutation,
  caches, or broad HTML validation. AF4d and AF4e now supply the scoped pseudo,
  invalidation, and conformance work needed to close AF4; broad selector
  coverage remains incomplete.
- AF4d implements the typed Selectors Level 4 tree-structural subset `:root`,
  `:empty`, `:first-child`, `:last-child`, and `:only-child`; see
  `docs/css/af4d-tree-structural-pseudo-class-matching.md`. It includes
  ASCII-case-insensitive keyword classification, legacy single-colon
  pseudo-element diagnostics, truthful A/B/C specificity, parser-backed
  matching, and the original conservative full-document text invalidation
  baseline, now refined by AF9's active `:empty` dependency lookup. Browser advances
  its retained style-input generation only when CSS returns `Some(plan)`, while
  text remains independent direct Layout input. Dynamic/functional pseudos,
  pseudo-elements, selector escape decoding, and identity-directed structural
  invalidation remain gaps.
- AF4c implements CSS-owned HTML host-language comparison for the already
  supported selector subset; see
  `docs/css/af4c-html-host-language-selector-comparison.md`. HTML type and
  unqualified attribute names use asymmetric selector-side ASCII lowercasing,
  foreign names remain exact, Quirks-only ID/class value comparison is
  document-wide, and HTML's exact 46-name default insensitive attribute-value
  inventory applies across all six supported value operators. Policy is keyed
  from effective semantic attribute identity and ordinary matching remains
  borrowed and allocation-free.
- AF4c does not add attribute-selector `i`/`s` modifiers, namespace selector
  syntax, selector semantic escape decoding, XML-document matching, DOM
  mutation/scripting semantics, broader DOCTYPE classification, new
  invalidation behavior, or broad selector coverage. Existing selector
  specificity, serialization, and debug schema remain unchanged.
- AF4e completes AF4; see
  `docs/css/af4e-selector-invalidation-parser-conformance-closeout.md`. Browser
  now preserves composable neutral publication facts and resolves surviving
  versus historical mutation targets transactionally. CSS classifies each
  publication once and produces at most one capability-authorized Style
  request, while text and unknown mutations retain independent intrinsic
  Layout consequences. Text-sensitive `:empty` behavior therefore cannot
  reuse stale retained style. A bounded, versioned higher-level matcher report,
  a real-parser conformance matrix, separate synthetic selector-DOM invariant
  fixtures, and one-source direct/materialized parity preserve unsupported,
  invalid, parser-limit, matcher-limit, and selector-DOM errors as distinct
  outcomes. AF4a-AF4e satisfy the AF4 parent independently of future
  cascade-winner ordering.

Major missing families remain:

- borders:
  - full `border` shorthand support
  - `border-width`, `border-style`, and `border-color` shorthands
  - additional border styles beyond the supported subset
  - border radius
  - border images
  - logical border properties
- outlines:
  - `outline-offset`
  - `auto` and additional outline styles beyond the supported subset
  - rounded outline geometry
- CSS shorthand and multi-component declaration expansion:
  - foundation exists for CSS-owned shorthand expansion
  - only the narrow `outline` shorthand subset is currently supported
  - broad shorthand parsing is not yet supported
  - current feature work should prefer explicit longhands unless shorthand
    support is part of the issue scope
- fonts and text: [AM2 property foundation](css/am2-typography-property-foundation.md)
  defines inherited computed font, line-height, whitespace, wrapping, alignment
  and transform inputs. See the [AM typography closeout](rendering/am10-typography-closeout.md)
  for the delivered document subset and regression coverage.
  - deferred font CSS includes the `font` shorthand and system font shorthand
    keywords, relative and keyword font sizes, relative font weights,
    explicit oblique angles, font stretch and variant longhands, and
    font-relative line-height units
  - [AM3 font selection](rendering/am3-font-selection-contract.md) matches
    static faces by family, style and weight against a configured inventory.
    Host font discovery, full Unicode caseless family lookup, localized
    aliases, built-in cursive/fantasy and specialized generic mappings,
    synthetic faces, variable axes and glyph/cluster fallback are deferred.
  - [AM4 font measurement](rendering/am4-font-measurement-contract.md) exposes
    static OpenType metrics and scalar advances through Layout's text input.
    Desktop measurement and drawing still use egui pending the shared
    paint handoff. Kerning, ligatures, shaping, per-glyph face fallback and
    outline bounds are outside this measurement subset.
  - [AM5 text runs and shaping](rendering/am5-text-run-and-shaping-contract.md)
    records source spans and separates shaping support from missing glyphs.
    Script and direction itemization, cluster shaping, emoji presentation,
    mark positioning and a face-matched glyph paint backend are deferred.
  - [AM6 whitespace and case processing](rendering/am6-whitespace-and-text-transform.md)
    applies the six computed whitespace modes to document text and performs
    unconditional Unicode uppercase and lowercase mapping before measurement.
    Position-dependent tab stops, `tab-size`, language-dependent segment
    breaks, contextual case mapping and `capitalize` remain deferred.
  - [AM7 line breaking](rendering/am7-line-breaking.md) uses Unicode soft
    opportunities and extended grapheme boundaries for document text. Layout
    honors the supported `word-break` and `overflow-wrap` policies.
    Hyphenation, language-tailored CJK punctuation, dictionary segmentation
    and shaping across line breaks are deferred.
  - [AM8 inline alignment](rendering/am8-inline-alignment.md) resolves
    font-based line extents, signed leading and shared baselines. Horizontal
    LTR lines support left/start, right/end and center. Atomic inlines support
    baseline, top and bottom alignment.
  - Justification, direction-aware alignment, non-baseline alignment of
    ordinary inline subtrees, other `vertical-align` values and last-line
    inline-block baselines remain deferred.
  - unsupported text CSS includes the expanded `white-space` grammar and its
    component longhands, `text-align: match-parent`, `text-align-last`, `text-justify`,
    language-sensitive and combined transforms, and phrase-based breaking
  - AM9 supports underline, overline and line-through with independent inline
    decoration origins, solid and double strokes, color, thickness, horizontal
    underline position and offset, and font-table or deterministic fallback
    metrics. Paint bounds stroke expansion for deeply nested origins. See
    [the AM9 contract](rendering/am9-text-decoration.md).
  - remaining text decoration gaps include the shorthand, dotted, dashed and
    wavy strokes, font-relative units other than percentages, device-pixel
    thickness floors, decoration skip controls including skip-ink, spans
    across inline box edges, full line-edge spacing and descendant-ink
    adjustment, propagation beyond one inline formatting context, blink
    animation, spelling/grammar markers, bidi/ruby/vertical writing modes,
    decoration inside native text controls, and UA stylesheet link underline
    behavior
- [AP2 CSS visual inputs](css/ap2-visual-properties.md) implement layered
  background longhands and shorthand, physical borders and radii, CSS URL
  images and linear gradients, shadows, opacity, 2D transforms and scoped
  filters. Remaining CSS gaps include radial and conic gradients and image
  selection functions, expanded background positions and clipping, border
  images, functional sRGB colors, 3D transforms, extended filters,
  `clip-path` and masks.
- complete float and clearance compatibility, and the remaining
  [advanced layout and fragmentation gaps](#advanced-layout-systems)
- positioning: complete positioned sizing and inset resolution, dynamic sticky
  and fixed scrolling behavior, and full CSS
  stacking/compositing beyond the AB3/AB4 supported positioned integer
  `z-index` and stacking-order execution subset
- sizing: full intrinsic sizing keywords and browser-compatible min/max nuance
- overflow: scrollbars, scroll containers, scroll offsets, overflow-x/y split
  behavior, viewport/body overflow propagation
- selectors and media: broad selector coverage, pseudo-classes,
  pseudo-elements, attribute-selector `i`/`s` modifiers, namespace selectors,
  standards-conformant selector escape decoding, XML-document matching,
  identity-directed/targeted selector invalidation and per-node reverse
  dependency graphs beyond AF9's owned selector index, media queries, and
  container queries
- custom properties and variables
- cascade and scoping: cascade layers and layer ordering, rollback semantics,
  `revert`, `revert-layer`, CSS `@scope`, scope proximity, scoped styles,
  Shadow DOM, encapsulation ordering, and runtime user stylesheet management
- animations and transitions as declaration sources or runtime systems
- style systems and APIs: general style sharing, advanced selector
  invalidation beyond AF9's bounded dependency artifact, CSSOM,
  `getComputedStyle()`, and JavaScript-facing style APIs
- CSS Values and Units beyond the current narrow subset
- CSS Color beyond the current narrow keyword and hex subset
- WPT-backed broad CSS conformance

## Layout

[Milestone AL is complete](rendering/al10-normal-flow-layout-closeout.md) for
the supported horizontal normal-flow subset. Layout maps computed display to
generated boxes, normalizes mixed children, and places block containers with
used box-model geometry and supported adjoining margin collapse. Inline
contexts collect normalized items and produce measured lines and fragments,
including atomic inline images. AK also supplies replaced sizing for block
images. Layout owns the geometry Paint consumes and that Browser can reuse
in compatible frames. Internal snapshots and the three AG normal-flow
fixtures document the covered behavior.

[AN1](rendering/an1-positioning-floats-fragmentation-contract.md) defines the
Layout-owned placement and fragment contract.
[AN2](css/an2-placement-property-inputs.md) supplies typed CSS inputs for physical
insets, float and clear, and page/column break controls. The `inset` shorthand
and legacy `page-break-*` aliases participate in the cascade. Logical
insets and logical float/clear, region break values and newer break syntax,
and inset functions or unsupported length units remain deferred.
[AN3](rendering/an3-containing-block-resolution.md) resolves Layout-owned
content, padding, initial and fixed viewport references and exposes used
dimensions and supported percentage bases. Positioned inline fragment
references fall back to the initial containing block.
[AN4](rendering/an4-relative-positioning.md) resolves physical relative
insets for in-flow blocks and flex items with used geometry. Paint uses
visual positions while flow retains the original rectangles. Line-placed
inline offsets, logical and writing-mode remapping, and offset-driven
scrollable overflow remain deferred.
[AN5](rendering/an5-absolute-positioning.md) places out-of-flow absolute
boxes and image replacements against used containing blocks. The subset
includes physical insets, auto anchors, opposing-inset fill and existing
intrinsic shrink-to-fit contributions. Full shrink-to-fit compatibility,
line-accurate static positions, cross-scope inline placement, overflow clip
escape and distributed auto margins remain open.
[AN6](rendering/an6-fixed-sticky-positioning.md) places supported fixed boxes
out of flow against the static viewport. Sticky boxes stay in flow with
computed insets available for future scrollport constraints. Dynamic fixed
attachment, sticky adjustment, transform and paged references, and
automatic stacking contexts remain deferred.
[AN7](rendering/an7-float-placement.md) supplies physical float placement and
avoidance for the supported subset. [AN8](rendering/an7-float-placement.md#an8-clearance)
adds physical clearance against earlier floats in the same context.
[AN9](rendering/an9-continuous-fragment-output.md) exposes continuous box
fragments, existing line fragments, and typed break controls and candidates
from Layout.
[AN10](rendering/an10-positioning-floats-fragmentation-closeout.md) shares
continuous fragment geometry and clips with Paint, exercises positioned and
floated geometry and stacking, and verifies retained invalidation for placement
and break changes. AG layout expectations and internal snapshots cover the
supported static cases.

[AO12](rendering/ao12-advanced-layout-closeout.md) closes the static advanced
layout foundations for Flexbox, Grid, Tables and Multi-Column. The
[Advanced Layout Systems section](#advanced-layout-systems) tracks the
remaining compatibility work.

Missing or incomplete:

- full float placement and avoidance, logical `clear`, and dynamic
  recomputation of adjoining parent margins around potential clearance
- complete positioned layout, including general shrink-to-fit, auto margins,
  line-accurate static anchors and inline-fragment containing blocks
- dynamic fixed attachment and scroll-dependent sticky adjustment
- complete fragmentation, including break selection inside child blocks and
  continuation across page and column fragmentainers, full paged media and regions
- writing modes and logical-axis remapping
- language-dependent whitespace and advanced Unicode line breaking,
  hyphenation, bidi, shaping, font fallback and alignment beyond the
  [AM8 horizontal subset](rendering/am8-inline-alignment.md)
- full block-in-inline fix-up, `display: contents` and standalone `flow-root`
- full inline decoration propagation, inline outlines, slice hit testing and
  inline overflow
- full replaced-element and intrinsic-size compatibility, including more
  general percentage height and aspect-ratio behavior
- percentage margins and padding, automatic horizontal margin distribution,
  `box-sizing`, CSS min/max-height and remaining margin-collapse cases
- scrolling, scroll containers, scrollbars and per-axis overflow
- transforms and transform-created containing blocks, anchor positioning and
  top layer
- full CSS stacking/compositing beyond the AB3/AB4 supported positioned
  integer `z-index` and stacking-order execution subset, including
  GPU/compositor positioning
- full CSS layout compatibility across formatting contexts and edge cases

## Paint / GFX

The [AP1 paint fidelity contract](rendering/ap1-paint-fidelity-architecture-contract.md)
defines ownership, handoffs and regression evidence for Milestone AP.
[AP2](css/ap2-visual-properties.md) supplies typed CSS inputs and impact
metadata. Layered background drawing, CSS image paint sources, rounded
borders and effect application are implementation work for AP3–AP10. AP11 qualifies structural
and feasible raster evidence. AP12 records the supported subset at closeout.
Compositor and GPU layers, a larger retained scene graph, full dirty-region
rasterization and complete effects and color management are deferred beyond AP.

Current supported subset:

- Milestone AA's supported paint model, invariants, limitations, and future
  attachment points are closed out in
  `docs/rendering/aa9-paint-model-invariants-extension-points.md`.
- Milestone AB's supported stacking, semantic layering, paint invalidation,
  repaint execution, debug-surface, and future attachment-point model is closed
  out in
  `docs/rendering/ab8-stacking-compositing-invalidation-closeout.md`.
- deterministic AA paint ordering for box background, box border, list marker,
  overflow clip scope for contents and descendants, inline formatting content,
  child subtrees in layout order, and box outline; see
  `docs/rendering/aa7-deterministic-paint-ordering-layering-rules.md`
- deterministic Paint-owned paint-operation debug snapshots for structural visual
  regression coverage of the supported AA paint subset; see
  `docs/rendering/aa8-paint-debug-visual-regression-surface.md`
- basic paint-time overflow clipping when Layout exposes an overflow clip; see
  `docs/rendering/aa6-overflow-clipping-paint-behavior.md`
- narrow AB3/AB4 z-order and stacking-order execution supported subset:
  authored/computed
  `z-index: auto | <integer>` is supported, but affects paint ordering only for
  generated boxes where `position != static`; positioned boxes with integer
  `z-index` can create paint-owned child stacking contexts; AB4 orders those
  child contexts around the context source subtree through deterministic
  negative, zero, and positive stacking slots, with semantic order snapshots,
  operation snapshots, and immediate painting routed through
  `StackingContextTree::ordered_slots`; see
  `docs/rendering/ab3-z-order-layering-semantics.md` and
  `docs/rendering/ab4-stacking-context-paint-order.md`
- AB5 structured paint invalidation foundation: explicit repaint triggers,
  conservative `Document`/`Viewport` scopes, deterministic paint invalidation
  requests/state, and runtime-owned pending paint dirtiness; see
  `docs/rendering/ab5-structured-paint-invalidation-model.md`
- AB6 basic targeted repaint execution uses the structured AB5 invalidation
  model with conservative `Document` and `Viewport` execution scopes;
  browser/runtime derives repaint scope, and GFX consumes the selected scope;
  see `docs/rendering/ab6-basic-targeted-repaint-behavior.md`
- AB7 deterministic debug and regression surfaces expose paint-owned
  stacking/layering decisions and browser/runtime-owned invalidation/repaint
  planning through semantic, backend-independent snapshots; see
  `docs/rendering/ab7-deterministic-debug-regression-coverage.md`

Missing or incomplete:

- full border rendering beyond the supported physical solid-border subset
- full outline rendering beyond the supported rectangular longhand subset
- border radius
- background images and advanced background painting
- shadows, transforms, opacity, filters, and advanced clipping interactions
- full CSS stacking/compositing remains missing beyond the AB3/AB4 supported
  positioned integer `z-index` and stacking-order execution subset, including:
  - complete CSS painting order for all formatting contexts
  - full stacking-context creation triggers beyond positioned integer
    `z-index`
  - opacity-created stacking contexts
  - transform-created stacking contexts
  - filter/backdrop-filter-created stacking contexts
  - perspective and 3D transform stacking behavior
  - mix-blend-mode, isolation, and blending/compositing semantics
  - contain/containment and will-change-related stacking/compositing behavior
  - clipping and paint-order interactions beyond the AN positioned subset,
    including positioned descendants escaping intervening clips
  - complete CSS-compatible `z-index` behavior across all stacking-context
    triggers, formatting contexts, and positioned-layout cases
  - inline, float, table, flex, grid, and pseudo-element painting-order
    interactions
  - top layer behavior such as dialogs/popovers
  - scroll containers, scrollbars, clipped descendants, and advanced overflow
    interactions
  - masks, clip-path, advanced clipping, and border-radius clipping
    interactions
  - compositor layer promotion, retained display lists/scenes, GPU compositing,
    and compositor-layer invalidation
- advanced optimized repaint remains missing: retained paint scenes/display
  lists, minimal dirty-region propagation, paint-source-scoped repaint,
  compositor-layer invalidation, GPU compositing, and backend partial
  raster/partial repaint execution are not implemented
- scrollbars and scrollable overflow painting
- selection painting outside supported text-control paths
- font fallback and advanced text shaping
- flex/grid/table-specific paint behavior where future layout data requires it
- pixel/raster visual regression infrastructure

Notes:

- Basic paint-time overflow clipping is supported when Layout exposes an
  overflow clip; Layout owns overflow semantics, and Paint consumes final layout
  clip metadata. See
  `docs/rendering/aa6-overflow-clipping-paint-behavior.md`.
- AA8 visual regression coverage is structural Paint-owned paint-operation
  snapshotting, not screenshot or pixel comparison. Browser/runtime may expose
  this debug output but does not define paint semantics.
- AB7 snapshots are semantic debug/regression surfaces for stacking and
  invalidation, not pixel/raster visual regression infrastructure.
- AB8 uses "compositing semantics" to mean the current semantic paint layering
  model and future compositor extension points. It does not mean compositor
  layers, GPU layers, retained scenes, dirty-region invalidation, or backend
  partial-raster behavior are implemented.

## Browser Runtime / Platform

AT2 (#1242) introduces [session-scoped storage keys, network partitions and
explicit time](platform/at2-storage-boundaries-and-time.md) for Browser-issued
Fetch requests. Partitioning uses the exact top-level HTTP(S) origin. A fixed
clock and namespace reset support deterministic tests. Schemeful
registrable-domain sites, nested context partitioning, profile
UI and web storage APIs are still deferred.

AT3 (#1243) adds [typed HTTP cache storage and lookup](platform/at3-http-cache-model.md)
for completed GET 200 responses with partitioned keys, per-entry byte limits,
and redacted decisions. AT4 (#1244) adds [explicit freshness, validators,
and `Vary` matching](platform/at4-http-cache-freshness.md) for
`Accept` and `Accept-Language` with one representation per partitioned key.
Heuristic freshness, obsolete HTTP-date formats, leap seconds, `immutable`,
and stale-serving extensions remain deferred. AT5 (#1245) adds [opt-in
conditional Fetch revalidation and bounded 304 updates](platform/at5-http-cache-revalidation.md)
for one matching stale representation. AT6 (#1246) adds [Fetch cache modes and
loader integration](platform/at6-fetch-cache-integration.md), including fresh-hit
delivery and session cache retirement. AR10 prepares default GET and no-store
POST policy, and AR11 owns submission dispatch. Only-if-cached, caching redirect
responses, general 304 header updating, multiple variants, stale-if-error, and
background revalidation remain deferred.

AT7 (#1247) adds [bounded partitioned cookie storage](platform/at7-cookie-storage.md)
from eligible wire response heads, with typed attributes, deterministic expiry
and redacted decisions. AT8 (#1248) adds [request Cookie selection](platform/at8-cookie-request-headers.md)
with credential modes, schemeful SameSite checks, and cache bypass for attempts
with cookies. Full cookie compatibility, CHIPS, schemeful-site partitioning, exact
SameSite provenance on reload and history, and script access remain deferred.

AT9 (#1249) adds [network storage quotas, deterministic eviction and selective
clearing](platform/at9-network-storage-quotas.md) for active profile and private
session namespaces, including per-storage-key limits and redacted usage and
eviction diagnostics. Independent runtimes have separate budgets. Disk
persistence, restart recovery, and profile management UI remain deferred.

AJ4 implementation candidate (#1135):

[Document character decoding](platform/aj4-document-character-decoding.md) selects
UTF-8 from AI8's aggregate charset, supports the six WHATWG UTF-8 labels, records
missing/empty defaults and rejects other nonempty labels before AJ3 activation.
HTML's existing decoder supplies typed malformed-sequence and incomplete-at-EOF
counts; their derived total preserves the facade decode_errors contract. Existing
parser terminal paths carry EOF-qualified reports. Cancellation/repeated starts
remain silent; interrupted decoder evidence can be unavailable. Failed Browser
documents cannot acquire late diagnostic enrichment. Snapshots remain redacted,
bounded and deterministic. Backend Counters.decode_errors becomes an accessor.

BOM sniffing/switching/removal and meta charset scanning/restart remain gaps. A
UTF-8 BOM is retained as U+FEFF and can select quirks before a doctype. Legacy
encodings, complete HTML encoding determination and full page assembly are not
claimed. Validation and owner review remain separate from implemented capability.

[Fresh AJ4 validation](platform/aj4-document-character-decoding.md#candidate-validation-2026-11-23)
records passing targeted, subsystem, conformance, fuzz, build and deterministic
runtime lanes. Full CI and both complete workspace configurations still fail the
same nine native Chromium tests freshly reproduced on exact clean base
`a7eac925af1bd60d0584fa37eade1666fe2f8be5`. Aggregate CI is not green. Native
startup was visually inspected; manual page navigation remains unqualified.

AJ3 implementation candidate (#1134):

The [main document response preparation contract](platform/aj3-main-document-response-preparation.md)
adds explicit status/declared-HTML/disposition applicability, typed pending failure,
204/205 non-replacement, deferred history/activation and checked request reservation.
The actual active document/work/origin/base/input/AC identities remain live while a
replacement waits. Active identity derives only from its installed FetchRequest;
there is no writable nav_gen. AI owns immutable disposition type extraction and
existing body limits. Invalid disposition remains observable but is ignored for
disposition applicability; valid attachment/extension types fail with unsupported
download handling. Eligible 404/500 and empty HTML use the existing parser path.
Body/parser/commit/stylesheet settlement and active-frame evidence stay distinct.
Candidate validation/owner review remain separate from implementation capability.
The [AJ3 candidate validation](platform/aj3-main-document-response-preparation.md#candidate-validation-2026-11-23)
records passing issue/subsystem/AG/parser/fuzz/build/runtime lanes and the failed
aggregate: nine native macOS Chromium ownership failures, freshly reproduced on
the exact clean base. Complete green CI and manual visual navigation remain
unqualified; inherited failures are not candidate passes.

Strict declared text/html support intentionally rejects missing/empty/unusable or
non-HTML MIME; sniffing and complete charset handling remain gaps. Downloads,
filenames, full disposition recovery, 304 cache merging, 206/226 reconstruction,
full navigation/history/security/events and complete stylesheet/page assembly
remain unsupported. AJ3 does not close Milestone AJ.

AJ2 implementation candidate (2026-11-22, #1133):

The [document completion and lifecycle observation contract](platform/aj2-document-load-completion-and-lifecycle-observation.md)
records accepted main-body completion independently of response admission and
accepted parser completion. Browser retains typed fatal causes and available
contextual response/redirect facts without admitting failure context as a
document response. Existing state derives current supported stylesheet settlement,
including CSS runtime completion after parse installation. Pending work,
unavailable evidence and invariant failures remain distinguishable. Missing or
invalid stylesheet response bases retain usable preview CSS.

Bounded redacted lifecycle Debug, canonical dependency order and focused
production-path regressions cover these capabilities. Candidate qualification,
owner review and issue closure remain separate. The [initial candidate validation](platform/aj2-document-load-completion-and-lifecycle-observation.md#initial-candidate-validation-2026-11-22)
recorded 396/407 default/observation unit tests plus 5 integration tests each,
and runtime and required AG suite passes. The [diagnostic correction validation](platform/aj2-document-load-completion-and-lifecycle-observation.md#diagnostic-review-correction-validation)
recorded 398/409 unit tests plus 5 integration tests each and 19 targeted AJ2
feature-enabled tests. The [stylesheet status correction validation](platform/aj2-document-load-completion-and-lifecycle-observation.md#stylesheet-status-correction-validation)
records 399/410 unit tests plus 5 integration tests each and 20 targeted AJ2
feature-enabled tests after adding the concurrent completion-message regression.
These are separate recorded runs, not fresh qualification of subsequent edits.
Full CI still fails nine native Chromium ownership tests,
reproduced on the clean exact base; the qualification record retains that failure
and manual visual limits. No response eligibility, complete assembly, new
stylesheet selection/import semantics or readiness/events are claimed. AJ3 #1134
owns response applicability and 204/205 active-document preservation. Character
encoding, integrated resource-backed conformance and the other AJ1/platform gaps
remain open; this entry does not close Milestone AJ.

AJ1 architecture contract (2026-11-22, #1132):

The [static document loading and page assembly contract](platform/aj1-static-document-loading-and-page-assembly-contract.md)
defines ownership, provenance/identity, overlapping loading/publication and
preview behavior, ordered stylesheet inputs, final static input settlement,
failure isolation, no-JS scope and the existing AF/AC rendering handoff.
It records the current subset separately from required architecture and future
capabilities. This is a documentation-only contract change awaiting owner review,
not implemented AJ loading, new test coverage or Milestone AJ completion.

Document/stylesheet response applicability (including 204/205 active-document
preservation, 304 and partial responses), character-encoding policy, complete
stylesheet selection/conditions/imports, explicit assembly outcomes/diagnostics
and integrated resource-backed conformance remain incomplete. Current previews,
attachment lifetimes and ordering are preserved. Unsupported imports, inert
scripts and unrelated image/font/media resources do not become implicit static
stylesheet dependencies. No existing executable gap is marked implemented;
cache/cookies, security enforcement, navigation/readiness/event-loop completeness
and the other documented resource/platform exclusions remain open.

Current AI foundation status (2026-11-21):

AI1–AI9 implement the bounded no-JavaScript Fetch/networking foundation and are
merged in master `f77a6834db4f71b99b195fc43d35d13991a790b5`.
[AI10's closeout assessment](platform/ai10-fetch-http-networking-response-handling-foundation-closeout.md)
consolidates typed request admission and immutable responses, ordered HTTP
fields, separate HTTP/network/body outcomes, fake and real HTTP/HTTPS execution,
Fetch-owned GET redirects with twenty follows and entered history, declared
MIME/charset/length metadata, bounded body/framing processing and AG networking
fixtures. This narrows the missing networking foundation; it does not establish
complete Fetch, resource loading, navigation or security policy. Font/Media
purpose metadata does not supply execution routes or loaders.

Exact merged-baseline [CI run 44943971694](https://github.com/joris97jansen/borrowser/actions/runs/44943971694)
passed, including aggregate CI qualification and required Rust status, source
provenance, networking suites/release qualification and native Linux Chromium.
That is baseline evidence, not qualification of the new AI10 documentation.
AI10 review, committed/hosted qualification, merge and formal issue/milestone
closure remain pending. Historical macOS native failures remain failures; Linux
success does not restore macOS Chromium support or prove networking equivalence.

The AI candidate entries below, including AI6/AI7's later dated sections, retain
their original implementation/validation checkpoint scope. Their uncommitted,
pending and legacy-behavior statements are superseded for current status by
the AI10 assessment, without rewriting results, source identities or decisions.

Historical AI9 working-tree checkpoint (before PR #1483): [fetch/network conformance](platform/ai9-fetch-network-conformance-fixtures-and-snapshots.md)
adds sixteen required runnable declarations / thirty-six rows and two explicitly
unsupported declarations, actual per-execution fake acquisition observations,
bounded collector shutdown/evidence, independent snapshots, incremental body
summaries, focused loopback evidence and required AG suite execution. Local
networking expectation verdicts remain separate from unsupported Chromium
networking coverage in v4 reports. Phase document counters/environment retain
their scope. No public endpoint is required by the new tests.
Expected and actual networking snapshots validate conditional lifecycle evidence
before verdict classification; missing post-Start progress remains ERROR even
with zero delivered bytes or known-failure metadata. Local XFAIL/XPASS reports
retain their declared explanation.

This is not committed-source, supported-native or hosted qualification and does
not make #1129 closeable. Existing AI8 metadata/Fetch behavior is consumed, not
reimplemented. JS networking APIs, cache/cookies/storage, full security policy,
HTTP/2/3, WebSockets and AJ/AK document/resource lifecycle work remain deferred.
Earlier dated references to AI9 as pending retain their historical scope.


Historical AI8 working-tree metadata checkpoint (before PR #1482):
[AI8 #1128](platform/ai8-response-metadata-and-loader-handoff.md) centralizes
aggregate declared MIME/charset and bounded declared-length metadata on the
existing immutable response handoff. Actual original request purpose, selected
response provenance, redirect/failure context and explicit HTTP status classes
are available independently of body completion and consumer acceptance. Browser
CSS consumes typed metadata with documented missing/empty compatibility and
intentional malformed/repeated-header behavior changes. Real/fake/local/supplied
paths share construction; fake/supplied metadata does not prove wire framing.

This is an uncommitted working-tree implementation, not committed-candidate or
hosted qualification, issue closure, or milestone completion. AI8 validation is
recorded in its contract. Earlier dated references to AI8 as pending describe
their historical checkpoints. MIME sniffing, charset decoding, broader encoding/
integrity/policy capabilities, Font/Media execution and full loader lifecycles
remain gaps. AI9 retains broader AG networking integration. No new routes,
cache/cookies/security enforcement, body parsers or generic loader machinery exist.

Addressing foundation status (2026-11-04):

AH1–AH9 implement the documented URL, origin, base URL and resource-addressing
foundation. [AH10 closeout](platform/ah10-url-origin-resource-addressing-foundation-closeout.md)
consolidates the supported subset, evidence and limitations. Completion here
refers only to the implemented addressing foundation, with the networking
qualification below explicit; it does not establish complete Fetch, security,
cache, navigation, scheme support, or standards conformance. AH10 separates
implementation scope from dated verification records and GitHub lifecycle decisions.

At the AH10 checkpoint, typed `ResourceAddress`/`ResourceIdentityKey` inputs exist. Browser's stylesheet
dispatch serializes retrieval keys into string commands; images and document
navigation retain their existing string handoffs. `CoreCommand::FetchStream` and
`net::fetch_stream()` still accept URL strings. **Project-owner acceptance
(2026-11-05):** the owner explicitly approved interpretation A: AH supplies typed,
normalized addressing foundations for future networking consumers, while
end-to-end typed transport is outside AH's accepted scope. The original criterion
“Future networking receives normalized typed resource addresses” is preserved;
this scope decision does not claim literal end-to-end receipt. The string-based
bus/network boundary remains incomplete, with typed integration deferred to AI.
See [AH10's dated owner decision](platform/ah10-url-origin-resource-addressing-foundation-closeout.md#project-owner-acceptance-decision-2026-11-05)
for its basis and the required eventual PR/issue traceability.

AI1 contract status (2026-11-05):

The [Fetch, HTTP networking, and response-handling architecture contract](platform/ai1-fetch-http-networking-response-contract.md)
is authored for #1121. This records a documentation deliverable, not a claim of
merge or implemented AI networking. Review, merge, qualification, issue closure
and Milestone AI completion remain separate; none is established by this entry.
AI2–AI9 retain implementation of typed requests/responses/headers, backend/fake
execution, controlled real HTTP(S), redirects, typed errors, centralized metadata
and networking fixtures. Existing string transport, configured backend redirects,
HTTP-status differences, partial streaming, file mapping, cancellation and legacy
diagnostic limitations remain unchanged.

AI1 defines incremental delivery and verified terminal outcomes while preserving
AH6 exact issued provenance/attachment identity, AH8 final-response stylesheet
bases and Browser document/base/origin lifetime. It distinguishes HTTP responses
from transport/body failure and consumer rejection. Ordinary admitted metadata
can survive origin-changing redirects; authorization and execution-derived fields
require specific handling. AH continues to represent credential-bearing URLs;
the intended initial AI admission limitation does not change URL syntax or enable
implicit backend authentication. Future AT cache capability composes with Fetch
coordination. Cache/cookies/security enforcement and broader AJ/AK loading remain
pending; existing Rust asynchronous delivery is not excluded by the no-JS scope.

AI2 implementation candidate (#1122):

[AI2's typed request contract](platform/ai2-typed-fetch-request-construction.md)
replaces the production Browser/bus/runtime/Fetch raw request payload with an
owned, admitted request. It preserves complete AH addresses and producer purpose,
actual optional initiator/origin identity, method/no-body semantics, ordered fields,
redirect intent and existing correlation. Purpose/route/slot combinations are
validated before execution. Navigation rejection and failed enqueue preserve
history, generation, committed documents and outstanding work. Address-bar
host:decimal-port HTTPS interpretation is explicitly preserved; hyperlinks do
not use that input policy. Request/field errors and command Debug are bounded and
content-redacted. Shared field representation supports repetitions/raw bytes;
executable requests reject unsupported duplicates, values and caller fields.

This updates the current typed-input boundary; it does not rewrite AH10's dated
scope acceptance. String response events and legacy backend adaptation remain.
**Initial credential admission does not prevent backend-followed credential-bearing
redirect targets from executing or generating Basic authentication.** AI5/AI6 own
that inherited limitation; a separate synthetic loopback characterization records
it. Current URL hop updates, the full redirect contract, typed responses/body,
backend/fake abstraction, staged failures, centralized metadata, cache/cookies,
security policy and broader AJ/AK lifecycle remain open under their existing issues.
AI2's local loader now converts the typed URL through Addressing's pinned native
file-path conversion: decoding happens once, query/fragment stay out of filenames,
and unsupported conversions/NUL fail without a literal-path fallback. This fixes
the normalized document URL regression; historical prefix-stripping observations
below describe the earlier loader. Native Windows/platform qualification,
image-status, cancellation/delivery and raw backend-error limitations remain.
Implementation/test coverage, final qualification, publication
and GitHub closure remain separate; this candidate entry claims no full-CI pass,
merge, issue closure or milestone completion.

AI2 correction qualification (2026-11-06): the affected subsystem/observation run
passes 463 tests, including native file decoding and the local document/CSS/image
runtime smoke. An isolated archive of base `92ab2963` and the candidate reproduce
the same nine native macOS ownership failures under identical serial commands on
the same host, with identical native sources and locked dependency coordinates.
The new full-CI attempt still fails at those nine tests; supplemental default and
HTML5 `--no-fail-fast` runs report no other failed target. Every subsequent CI
stage passes when run individually. This is reproducible baseline-failure
evidence, not a full-CI or native Linux/Windows qualification pass. See the
[AI2 qualification record](platform/ai2-typed-fetch-request-construction.md#focused-correction-qualification-2026-11-06)
for command, platform, source fingerprint, limitations and results.

AI3 implementation candidate (#1123):

[AI3's response contract](platform/ai3-typed-fetch-response-status-headers-body.md)
relocates and evolves response facts in `net`, with validated HTTP status,
ordered bounded fields, exact optional reported provenance plus immutable AH
parsing, per-field declared MIME/charset, and route-bound body accounting. Start,
Done and failure context share immutable metadata. HTTP 404/500 remain response
facts on every route; complete valid image bodies can decode even with error
status. Image response-start/terminal guards and typed cancellation replace the
directly touched string-based control flow. Debug is bounded and content-redacted.

Body delivery stays incremental under the existing 10/2/20 MiB caps. Null-body
204/205/304 delivery does not establish independent wire-framing qualification;
206 transfer completion does not imply a complete representation. The current
backend's trimmed/transformed header information is not recoverable;
AI5 retains framing, field-fidelity and interim-response qualification. AI6
redirects, AI7 broader failures, AI8 aggregate metadata, and AI9 networking
conformance remain open. No cache or security enforcement is claimed.

The eager navigation reset and generation/history architecture are preserved.
**204/205 active-document preservation is not implemented** (AJ3 #1134).
At AI3, HTML 304/206 preparation belonged to AJ3, CSS HTTP-status/range policy
to AJ7 #1138, and 304 merge/cache integration to AT5 #1245 / AT6 #1246.
AK4 #1145 now covers selected image acquisition and attachment lifetime. CSS may still accept HTTP-error text/css and existing
HTML/CSS may misuse partial responses. AI3 neither labels those behaviors
conformant nor introduces a navigation workaround. Implementation and validation
are distinct from publication, issue closure and milestone completion.

AI3's final affected-crate run passed 478 tests without ignores, and the final CI
attempt passed all three lint lanes plus CI/addressing conformance before failing
the nine native macOS ownership tests reproduced on base master `809a9b1e`.
Remaining independent CI stages passed, including parser/golden/WPT/fuzz runners,
debug/release builds, benchmark compilation and generated entities. Release and
fuzz-runner warnings remain explicitly qualified in the
[AI3 validation record](platform/ai3-typed-fetch-response-status-headers-body.md#local-validation-checkpoint-2026-11-06).
This is no claim of a green aggregate or fresh supported-host qualification.

AI3's subsequent response-header crash correction pins a local, checksum-traced
`ureq 2.12.1` patch. It requires a colon and nonempty token name before Header
construction and propagates parser errors before internal framing access.
Typed BadHeader becomes a redacted MalformedResponse terminal event; malformed
fields are no longer silently omitted. Direct-parser and actual loopback
HTML/CSS/image tests cover rejection and settlement. Source-integrity checks
enforce the reviewed two-file patch; all other locked packages/edges are unchanged.
This corrects the identified release-abort path without qualifying broader AI5
framing/encoding/interim behavior. Earlier validation above predates this patch;
see the [correction record](platform/ai3-typed-fetch-response-status-headers-body.md#pinned-response-header-crash-correction-1123).

Correction qualification passed 481 affected-crate tests, direct backend and
eighteen production route/field cases, the runtime smoke, integrity/dependency
checks, formatting and all three lint lanes. Isolated probes linked the actual
release backend under panic=abort and safely rejected the five colonless-field
examples. Full CI and both workspace aggregates still fail the native ownership
gate; all remaining independent stages passed. The unchanged upstream middleware
warning is newly visible through vendoring. These results qualify this specific
correction without claiming complete AI5 backend qualification.

The existing hosted Rust job now also invokes the complete
`make check-network-dependencies` gate immediately after the URL check. That
preceding check performs online locked metadata resolution before the network
checker's offline locked selection validation. Source-integrity unit tests alone
are not treated as proof of selected-package validation. See the
[hosted-gate correction record](platform/ai3-typed-fetch-response-status-headers-body.md#hosted-network-dependency-gate-correction-1123)
for local validation and remaining hosted qualification limits.
The exact URL-then-network sequence passed locally with an initially empty
Cargo home and unchanged lockfiles; workflow lint and all 37 CI-tool tests passed.
This is no claim that the edited hosted workflow or aggregate CI has passed.

AI4 implementation candidate (#1124):

[AI4's networking contract](platform/ai4-network-backend-and-deterministic-fake-network.md)
adds a private selected-response backend seam and deterministic in-memory fake.
Both real and fake acquisition feed the same production response admission,
streaming, cancellation, limits, byte accounting and terminal event handling.
Fake routes use AH fragmentless identity plus GET, preserve query distinctions,
reject duplicates, and provide fresh readers and actual per-request provenance.
Missing routes and configured pre-response/read failures settle predictably;
404/500 remain responses. The fake has no transport/file/native-TLS execution
or real fallback; direct files keep their separate loader.

This does not implement observable individual attempts or per-hop credential
protection. Existing ureq redirects/authentication limitations remain AI5/AI6;
AI7 detailed failure policy, AI8 aggregate metadata and AI9 AG networking work
remain deferred. Implementation, local validation, hosted CI, merge and closure
are separate. Local qualification passed 506 affected-crate tests, the
memory-only fake suite (21), three focused backend tests, rustdoc and the
production local-file/frame smoke. Full CI still fails the nine native macOS
Chromium ownership wrappers; unmodified master and candidate reproduce the same
1 passed / 9 failed / 1 ignored serial native result. Other workspace targets
and independent CI checks passed. Hosted qualification remains pending; see the
contract's validation record for exact scope and evidence.

AI5 implementation candidate (#1125), 2026-11-08:

The [AI5 acquisition/body-integrity contract](platform/ai5-real-http-response-acquisition-and-bounded-body-integrity.md)
records the accepted A–F implementation and Step G provenance/CI reconciliation
on the unmerged branch based on master `6c2789f3b90041fcc5dec2c53d5d2b1ee1c55194`.
This supersedes the legacy execution limitations in the dated AI1–AI4 entries
above; it does not imply those milestones originally supplied AI5 behavior.

- Real and fake acquisition retain the existing typed contracts and shared
  lifecycle. Backend redirects are disabled. 301/302/303/307/308 with any Location
  fail before Start, with response context and zero progress; no credential-bearing
  target or hidden replay is executed. Full traversal remains AI6 #1126.
- Initial fields/framing are validated before reader/decoder construction, with
  independent wire and typed-head budgets, checked u64 lengths and an explicit
  transfer-coding subset. Fixed and chunked completion, bounded extensions/trailers,
  payload progress and 205 zero-content verification replace earlier unqualified
  null-body/EOF behavior. Close-delimited EOF cannot prove application completeness.
- Shared identity/gzip/x-gzip processing preserves actual Content-Encoding and
  Content-Length occurrences. Encoded caps are 20/4/40 MiB and decoded caps remain
  10/2/20 MiB for HTML/CSS/images. Corruption, truncation and limits fail with
  immutable metadata/progress; no Done follows failure.
- HTTP/HTTPS persistence has positive and isolation tests, fail-closed observable
  transport checks, public rustls state inspection, restored timeouts, proxy-aware
  pool identity and atomic eviction. Private TLS encrypted buffers need not be
  empty. Momentary eligibility cannot guarantee arbitrary future peer behavior.
- Controlled diagnostics replace raw URL/prelude/header/decoder output. Concrete
  causes survive until projection; failed stderr writes do not prevent settlement.
  Real runtime tests qualify partial document/CSS/image failures, independent slots,
  navigation image retirement and controlled image-decoder status.
- The actual release panic=abort probe qualifies 36 HTTP/HTTPS workers, intentional
  SIGABRT and six finite supervisor controls. Local macOS evidence is distinct
  from hosted Linux execution. Windows/macOS hosted jobs are not enabled.
- Cumulative provenance retains the original archive/VCS/54-file manifest, four
  omissions and historical AI3 patch. The ten-file current patch is reverse/forward
  reconstructed and final hashes/locked features are checked. The Rust CI job
  retains existing gates and additionally runs the release probe and qualified
  example lint. Wiring is implemented; a hosted pass is not claimed.

Accepted local A–F baseline: 230 net and 394 Browser/runtime tests, with all 36
release workers and abort/supervisor controls passing. Step G local reruns preserve
those totals; 32 provenance tests and all 64 CI-tool tests pass, source/archive
reconstruction and resolved features pass, and the release Make target passes.
Formatting, affected Clippy and YAML wiring checks pass locally; actionlint and
hosted execution are not qualified. This is not complete workspace CI. See the
[Step G evidence matrix](platform/ai5-real-http-response-acquisition-and-bounded-body-integrity.md#step-g-local-qualification-record-2026-11-08).
At that initial Step G checkpoint, five private vendor pool tests remained
uncompiled/unexecuted because the isolated offline lane could not resolve
hootbin. Their existence was not counted as qualification. Step G review,
Step H, merge, issue closure and milestone completion remain separate.
No new issue represents an implementation phase.
AI7 #1127 retains broader failures/cancellation/timeouts; AI8 #1128 loader metadata
and AI9 #1129 AG networking integration remain pending. AJ/AK consumer semantics,
AT cache/304 merging and later platform/security features remain with their owners.

AI5 Step H local qualification, 2026-11-08 (unmerged candidate; final review pending):

- The accepted A–G production/configuration/test bytes remain unchanged. Fresh
  execution passes all 230 net and 394 Browser/runtime tests, all 36 release
  workers, intentional abort and bounded supervisor controls.
- The private vendor gap is resolved: isolated dependency preparation, followed
  by locked offline compilation of the actual unchanged vendor `#[cfg(test)]`
  sources, passes all ten pool tests, including the five new tests. This does
  not claim execution of the full upstream suite.
- The corrected Step G verifier passes 38 provenance tests and all 70 CI-tool
  tests. Published-archive verification, source reconstruction and all-feature /
  all-target dependency selection pass. Actionlint 1.7.7 now passes locally;
  the initial Step G actionlint limitation is superseded.
- Full `make ci` remains **failed** at native macOS Chromium ownership tests.
  Both complete default/HTML5 lanes report 2,929 passed, nine failed and 18
  inherited ignored tests. Clean unchanged master independently reproduces the
  same nine failing native wrappers. Every other Make CI gate was executed
  independently and passed, including builds, lint, fixtures and smoke checks.
- No hosted Linux/Windows evidence, publication, merge or issue closure is
  claimed. The [Step H evidence and closeout conditions](platform/ai5-real-http-response-acquisition-and-bounded-body-integrity.md#step-h-final-local-qualification-2026-11-08)
  distinguish the baseline-red local aggregate from readiness for final review
  and separately authorized draft publication. Hosted checks and reconciliation
  of their exact committed tree remain mandatory before merge/closure.

- AH1 completes the [URL, origin, and resource-addressing architecture contract](platform/ah1-url-origin-resource-addressing-contract.md)
  only. It establishes logical addressing ownership, HTML/CSS reference
  production, Browser document/base coordination, future networking/cache/policy
  consumer boundaries, a scheme-capability matrix, deterministic diagnostics
  requirements, and rules against further independent URL semantics.
- AH2 implements the dedicated `addressing` crate: immutable `BrowserUrl`,
  explicit components, absolute parsing and explicit-base resolution, typed
  fatal/implementation failures, ordered recoverable events, normalized
  serialization/equality, and credential-redacted debug output. The
  [AH2 contract](platform/ah2-typed-url-parsing-and-diagnostics.md) records the
  historical decision to use published, locked `url 2.5.7` with known limitations,
  retained independent expectations, and validation. This is not full WHATWG
  compliance. The image-source helper uses the boundary without changing HTML
  preprocessing, relative fallback, or resource loading.
- AH3 originally integrated maintained `rust-url` revision
  `7dc4ecbf4d29817e723e04ae94b14f1326764f61` using revision-pinned Cargo patches
  and the qualified consumer graph (adapter 1.2.1 / ICU 2.0). Production-API
  qualification matches 560/560 null-base and 336/336 explicit-base WPT outcomes.
  The earlier blocked checkpoint remains historical evidence below. Typed
  `DomainToAscii` callbacks are explicitly mapped; no resolver or consumer
  workaround is added. [Integration contract and reproduction](platform/ah2-typed-url-parsing-and-diagnostics.md#ah3-maintained-fork-integration-2026-10-28)
  record minimal patches, graph identity, corrected regressions and limitations.
  AH8 later advanced the current main/fuzz pin to
  `92f7fb395f9ffb2f706e7c664283781fd3b294a2` after source/graph qualification;
  earlier pins remain historical. The dependency-integration full CI passed.
  AH3 also added production-safe
  structural operation debugging: a pure formatter over the existing input,
  explicit base and typed result, with content-redacted URL Debug, ordered
  diagnostics, fatal categories and a failure-base consistency check. Exact URL
  expectations remain separate synthetic conformance evidence; production output
  intentionally cannot reconstruct the URL transformation. Literal snapshots
  cover success, failure, sensitive/opaque inputs and nested Debug. See the
  [privacy contract](platform/ah2-typed-url-parsing-and-diagnostics.md#ah3-structural-operation-debugging-2026-10-29).
  **AH3 acceptance is satisfied:** the final native audit covers missing/invalid
  bases, invalid references, opaque-base restrictions, unsupported schemes and
  deterministic diagnostics. Its two missing assertion groups now extend existing
  native tests; no production behavior changed. At that AH3 checkpoint all 32
  addressing tests, 896/896 pinned WPT outcomes, dependency enforcement and full
  local CI passed. The
  [completed acceptance matrix](platform/ah2-typed-url-parsing-and-diagnostics.md#ah3-final-native-acceptance-2026-10-29)
  records the historical closeout recommendation for #1113. Document-level base
  integration subsequently landed in AH4; broader creation contexts remain gaps.
- AH4 implements [Browser-owned document URL and frozen-base state](platform/ah4-document-url-and-base-state.md):
  typed document URLs, derived fallback, first applicable HTML base selection,
  relative/empty/rejected href behavior, ordered parser-publication facts, atomic
  rollback, stable image/stylesheet owner associations and retirement, Browser
  hyperlink resolution, and AH3-redacted internal diagnostics. Static final base
  state is chunk-independent. Resource discovery remains publication-boundary
  behavior: full HTML per-element loading/microtask timing, inherited about bases,
  overrides, non-UTF-8 contexts, base target and policy hooks remain unsupported.
  Browser retires stylesheet attachments and aborts their partial CSS buffers
  on navigation, replacement and tab removal using the owning request generation.
  A successfully committed preview remains an active document during parsing
  and after parser failure; an uncommitted response is not reusable.
- AH5 implements [typed origins and same-origin comparison](platform/ah5-origin-representation-and-same-origin.md):
  normalized tuple origins for http/https/ftp/ws/wss, shareable opaque identity,
  semantic serialization, privacy-safe Debug, and a selected 31-case pinned WPT
  origin-serialization lane. Browser retains ordinary http/https/file document
  origins and prepares complete state before acceptance mutations. Unsupported
  response contexts fail without binding history or installing address state.
  HTML chunks/completion require admitted response state; completion validates
  all immutable response fields and retains the original provenance snapshot.
  `file:` policy is fresh opaque identity per new load, retained through fragments,
  publications and same-document traversal. It defines no filesystem resource
  permissions or future local-resource same-origin enforcement. About inheritance,
  associated blob entries, and sandboxed creation remain unsupported; blob URL
  determination implements the actual no-entry fallback only.
- Navigation remains a Browser consumer. Other URL helpers and
  HTTP/HTTPS/file loading remain documented migration points.
- Historical AH4 loader/diagnostic observation: the old file loader included
  query/fragment text in its local path, cancelled images could remain Loading,
  and legacy diagnostics could expose raw URLs/credentials. AH4 did not resolve
  these gaps. AI2's native conversion and the AI5 candidate's image retirement
  and controlled diagnostics supersede those implementation observations; see
  their dated entries above. Full downstream cancellation remains AI7/AJ/AK work.
- AH6 implements [typed resource addresses and retrieval identity](platform/ah6-resource-addresses-and-identity-keys.md):
  complete normalized references, known purpose, operation-aware capabilities,
  fragmentless equality/hash and content-redacted diagnostics. Stylesheet slots
  retain complete references while Browser's dispatch records own exact issued
  retrieval URLs/generations. Network/runtime admission validates provenance,
  immutable response metadata and phase; failed command delivery settles locally.
  Unsupported stylesheet references create neither requests nor pending loads
  nor aborts in that integrated consumer.
  Existing CSS preview/cancellation behavior remains; image keys and the bus are
  unchanged. CssAbort clears buffers, not individual HTTP transfers; per-resource
  network cancellation and downstream worker acknowledgements remain unavailable.
- AH7 implements the [authored HTML resource-reference inventory](platform/ah7-html-resource-reference-discovery.md):
  on-demand ordinary-DOM traversal using committed document/base state, source
  identity/attribute and kind, complete resource addresses, ordered recoverable
  diagnostics, typed failures and explicit empty-reference outcomes. The finite
  matrix covers stylesheet links, image src, media-parent source src, anchors,
  forms, authored iframe src and inert classic/module script src. Script purpose
  adds no transport route or execution. The existing document-address diagnostic
  now appends redacted resource output, reachable through the runtime Tab accessor.
  Occurrences are never deduplicated by URL/key, and current-base inventory does
  not retarget existing loading associations or emit additional commands.
  Picture/srcset parsing/selection, other deferred reference combinations,
  media/nested-document loading, and script loading/execution were outside AH7.
  [AR10](platform/ar10-native-form-submission.md) later added effective form-action
  resolution from the native submitter and document context. CSS authored
  extraction subsequently landed in AH8. AH7 itself added no AG or CI
  infrastructure.
- AH8 implements the [CSS authored inventory](platform/ah8-css-resource-reference-discovery.md):
  parsed URL occurrences before cascade filtering, orthogonal shape/context and
  completeness, admitted-response external bases, observation-time inline bases,
  parser-backed unavailable-base independence, ordered diagnostics/capabilities,
  and redacted no-command Browser output. No URL-valued property, resource loader,
  effective dependency, or AG schema is added. Published parser revision
  `92f7fb395f9ffb2f706e7c664283781fd3b294a2` is pinned in both Cargo roots after
  required hosted source qualification and unchanged 35-package graph/checksum
  checks; frozen policy advanced only afterward. Its historical local Borrowser
  CI attempt failed nine native macOS ownership tests; remaining independent
  gates and direct consumer tests passed. Required clean CI/supported-host evidence
  remained pending at that historical local checkpoint. AH8 subsequently merged
  as PR #1449 / `1cef5bce`; this is not fresh AH9 qualification evidence.
- AH9 adds [local addressing conformance fixtures and structured synthetic snapshots](platform/ah9-addressing-conformance-fixtures-and-snapshots.md):
  22 runnable fixtures cover parsing/diagnostics/failures, resolution, committed
  document/base/frozen state, tuple/opaque relationships, same-origin, retrieval
  keys/capabilities and authored HTML/CSS discovery. Two unavailable creation
  contexts have explicit unsupported metadata. A feature-gated borrowed Browser
  observation uses production records; exact fixture snapshots preserve source
  distinctions without weakening production Debug privacy. A bounded offline
  driver validates every emitted and required declared request, preserves pending
  unserved work and supplies CSS through actual admission/runtime paths with its
  admitted final response base. The fixed local addressing suite is required in
  CI; original phase suites and Chromium formats remain unchanged. Chromium
  addressing capture is explicitly unsupported. Local targeted, subsystem,
  embedding, CLI, lint, parser/fuzz and build checks passed. The historical local
  checkpoint records failed full CI/HTML5 aggregates with nine reproduced native
  macOS ownership failures, pending Linux qualification, and an AH9 not-closeable
  conclusion. Those dated results remain in the AH9 contract.
- **AH9 completion update (2026-11-04):** [PR #1450](https://github.com/joris97jansen/borrowser/pull/1450)
  merged and #1119 closed. [Hosted run 41864987854, attempt 1](https://github.com/joris97jansen/borrowser/actions/runs/41864987854)
  passed the Rust addressing/default/HTML5 gates and native Linux x86-64
  ownership/pinned-Chromium qualification. Tested synthetic merge `48322eaf`
  (head `d26f44e7`, base `1cef5bce`) and published merge `b0e617ed` share tree
  `96995c3ff5b10e9ca3960d7a65f481f57ae94f12`; AH10 records full identities and
  job links. This supersedes pending supported-host qualification, not the failed
  macOS results, and does not qualify Chromium addressing comparison or an AH10
  revision. The separate special-branch proxy timing job was skipped.
- Remaining addressing limitations after the scoped foundation:
  inherited/override base contexts and full loading scheduling,
  remaining document-creation contexts, unified unsupported-capability diagnostics, and
  broader URL/origin/discovery conformance beyond the representative AH9 surface.
  The current `url` dependency is not fully qualified against WHATWG. Security
  policy and typed transport integration remain incomplete. AG remains unchanged
  at nine issues; AH9 adds local addressing evidence, not another AG milestone.

### AH-URL-001 — Upstream WHATWG URL parsing deviations

**Status (2026-10-29):** The historical parsing deviations below are corrected
by the exact qualified fork integrated for AH3. All independent pinned parsing
outcomes now match through `BrowserUrl`; the nine active parsing-deviation
records were retired only after reproduction. Historical observations remain
evidence, not current required behavior. Ten modern-graph IDNA corpus findings
and nine fork setter findings remain documented limitations; immutable AH3
parsing does not use mutation APIs. AH3 scoped acceptance is satisfied after the
final native audit; this does not complete Milestone AH or library-wide URL
qualification.

**AH10 reconciliation (2026-11-04):** the preceding status is the AH3 checkpoint.
The scoped foundation and current dependency/qualification status are consolidated
in [AH10](platform/ah10-url-origin-resource-addressing-foundation-closeout.md).
The observations and superseded decisions below remain historical; they do not
describe the current maintained-parser pin or establish library-wide conformance.

The following 2026-10-26/27 observations concern the earlier published dependency.
The focused consumer checks reproduced pre-AH2 behavior; no AH2 normalization or
loading regression was found. The earlier
statement about ordinary HTTP/HTTPS resolution was too narrow: a raw caret
reaches an HTTP request target unchanged. This establishes a concrete behavior
difference, not exploitability or a particular server's response.

**AH3 discovery update (2026-10-27):** full non-null-base WPT discovery
reproduces 22 file host/drive/separator discrepancies in these known classes.
Eleven further cases fall outside the accepted inventory: WPT 659 (non-special
parent traversal), 984–990 (unexpected HTTP empty-host failures), and 1004–1006
(non-special backslash path/authority changes). All 336 production outcomes were
compared with direct locked-backend outcomes; no adapter difference was found.
These newly observed dependency defects block AH3 acceptance. They are not
reclassified as accepted merely because the same dependency owns them. No local
workaround, new ignored test, or altered upstream expectation was introduced.
See the [complete discrepancy tables](platform/ah2-typed-url-parsing-and-diagnostics.md#discovery-results-and-attribution).

**Evidence provenance:** the earlier isolated investigation evaluated
`servo/rust-url` revision `00a6ce58d02f4e0d43c5ca0702c0bedb8b1ebf3a`.
Borrowser does **not** depend on that revision. Cargo.lock selects the published
crates.io `url 2.5.7` package (package source revision
`2387efa12d3d294d488bb77ab580a21b88868fd2`, checksum
`08bc136a29a3d1758e07a9cca267be308aeebf5cfd5a10f3f67ab2097683ef5b`).
The following published-dependency results were separately reproduced through
`BrowserUrl` and the image-source consumer on 2026-10-26; they are not inferred
from the upstream revision.

| Input | WHATWG expectation | Observed at investigated upstream revision | Confirmed locked `url 2.5.7` |
| --- | --- | --- | --- |
| `file:///w\|/m` | `file:///w:/m` | `file:///w\|/m` | `file:///w\|/m` |
| `file://host//w\|/m` | unchanged | `file://host/w\|/m` | `file://host/w\|/m` |
| `file:////w\|/m` | unchanged | `file:///w\|/m` | `file:///w\|/m` |

Additional **published 2.5.7** evidence (not attributed to the newer upstream pin):

| Input | WHATWG expectation | `BrowserUrl` / image-source result | Active consumer consequence |
| --- | --- | --- | --- |
| `file://example.net/C:/` | Host retained; unchanged URL | `file:///C:/` / same | Image discovery sends that string; the macOS file loader attempts local `/C:/`, not a remote authority operation. |
| `http://example.test/a^b` | `http://example.test/a%5Eb` | Raw caret retained / same | Raw and encoded forms produce distinct image keys and distinct HTTP request paths; loopback transport confirms `/a^b` versus `/a%5Eb`. |
| `non-special:opaque  ?hi` | `non-special:opaque %20?hi` | Two spaces retained / same | Discovery can enqueue it, but the HTTP client rejects this hostless non-HTTP URL before a response. |
| `https://xn--/` | Accepted unchanged | `InvalidDomain` / `None` | Discovery rejects the reference; no image fetch is enqueued. |

All these observations match master `7b2189c0b5fe8570fa7113de6d0e925e81941635`'s
parser/helper behavior. The file loader is a separate pre-existing limitation:
it strips `file://` and calls `File::open` on the remaining platform path; it
does not implement remote file-authority semantics or reparse the URL. The
repeated-slash cases change serialized keys, but a different filesystem object
is not inferred solely from redundant separators. No native Windows file-I/O
claim is made from macOS tests.

The [AH2 consumer trace](platform/ah2-typed-url-parsing-and-diagnostics.md#consumer-impact-assessment)
records the exact paths, master comparison, and tests. Further file host-loss,
repeated-slash and round-trip cases remain in the unchanged standards fixtures
and [discrepancy evidence](platform/ah2-typed-url-parsing-and-diagnostics.md#retained-standards-discrepancies).
Do not assume affected file strings preserve identity across reparsing. This
entry does not classify all file URLs as unsupported; file-origin policy remains
separately unresolved under AH1.

**Decision:** Do not patch or fork the dependency for AH2. Revisit when a current
consumer requires the affected behavior, a security or correctness blocker is
demonstrated, or a qualified upstream correction becomes available.

References: [PR #1103](https://github.com/servo/rust-url/pull/1103),
[PR #1119](https://github.com/servo/rust-url/pull/1119),
[PR #1147](https://github.com/servo/rust-url/pull/1147),
[caret correction PR #1141](https://github.com/servo/rust-url/pull/1141),
[ASCII-domain issue #1135](https://github.com/servo/rust-url/issues/1135),
[WHATWG path percent-encode set](https://url.spec.whatwg.org/#path-percent-encode-set),
[WHATWG parsing states, including opaque paths](https://url.spec.whatwg.org/#concept-basic-url-parser),
[WHATWG domain-to-ASCII](https://url.spec.whatwg.org/#concept-domain-to-ascii).

### Current supported subset

- AC1 runtime-owned retained render state foundation: `PageState` owns
  `RetainedRenderState`, typed `RenderEpoch` semantics, deterministic retained
  render-state debug snapshots, no-op epoch preservation, fallible recompute
  epoch correctness, and explicit frame-local identity non-retention; see
  `docs/rendering/ac1-retained-render-state-runtime-contract.md`.
- AC2 stable retained render identities: browser/runtime owns typed retained
  render identities, uses DOM IDs only as anchors/provenance, treats full
  document replacement as a retained identity boundary, prunes removed
  artifacts before allocation, avoids retained ID recycling within the active
  document identity lifetime, exposes deterministic retained identity debug
  output, and keeps layout, paint, stacking, and traversal/source-order IDs
  explicitly frame-local; this does not add style/layout/paint caches,
  dirty-state planning, retained layout trees, retained paint scenes/display
  lists, compositor/GPU concepts, or dirty-region rendering; see
  `docs/rendering/ac2-retained-render-identities.md`.
- AC3 explicit dirty-state tracking: browser/runtime owns typed style, layout,
  and paint dirty entries with deterministic reasons, scopes, propagation,
  merge/deduplication behavior, conservative document/viewport fallbacks, and
  retained dirty-state debug output; this does not add retained layout caches,
  retained paint caches, dirty-region rendering, compositor/GPU concepts, or
  broad browser-owned CSS property-impact classification; see
  `docs/rendering/ac3-explicit-dirty-state-tracking.md`.
- AC4 deterministic render work planning: browser/runtime derives an explicit
  pre-execution `RenderWorkPlan` from retained dirty state, pending
  invalidation work, and existing retained style artifact state; plans expose
  restyle, relayout, repaint, and conservative fallback decisions through
  deterministic debug output; this does not add retained layout caches,
  retained paint caches, targeted relayout, dirty-region rendering,
  compositor/GPU concepts, retained display lists/scenes, or a browser-owned
  CSS property-impact table; see
  `docs/rendering/ac4-deterministic-render-work-plans.md`.
- AC5 retained style artifact reuse: browser/runtime keys retained
  `ResolvedDocumentStyle` and `ComputedDocumentStyle` artifacts by retained
  identity domain plus style-input and stylesheet generations, reuses them for
  no-op and viewport-only style-clean updates, conservatively discards them on
  full style invalidation such as stylesheet or document replacement changes,
  records reuse/recompute/discard lifecycle counts in deterministic debug
  output, and keeps CSS ownership of selector matching, cascade behavior,
  computed values, inheritance, property meaning, and style-tree construction;
  this does not add fake selector dependency tracking, browser-owned CSS
  property impact tables, retained layout caches, retained paint caches,
  display lists/scenes, compositor/GPU concepts, or dirty-region rendering;
  see `docs/rendering/ac5-retained-style-artifact-reuse.md`.
- AC6 retained layout artifact foundation: browser/runtime owns retained
  layout artifact lifetime, keys, counters, dirty-state integration, and debug
  accounting while Layout owns retained layout artifact materialization,
  geometry, formatting behavior, layout order, and layout metadata. No-op and
  safely classified paint-only updates can reuse retained layout. Requested
  relayout scopes are explicit, and narrower scopes conservatively execute as
  document relayout when Layout cannot safely perform true targeted relayout;
  see `docs/rendering/ac6-retained-layout-artifact-foundation.md`.
- AC7 retained paint artifact reuse and repaint planning: browser/runtime owns
  retained paint artifact lifetime, keys, counters, repaint planning,
  conservative fallbacks, and debug reporting while Paint owns the semantic
  paint artifact, stacking contexts, paint ordering, semantic layers, and
  primitives. No-op frames can reuse retained paint artifacts when runtime keys
  still match, and paint-only changes can plan repaint without relayout where
  CSS-owned impact classification supports that; see
  `docs/rendering/ac7-retained-paint-artifact-reuse-repaint-planning.md`.
- AC8 incremental rendering debug snapshots: browser/runtime exposes
  deterministic retained-state, dirty-state, render work-plan, execution-trace,
  generation, artifact lifecycle, reuse/recompute/discard, and conservative
  fallback debug output for retained rendering decisions. These snapshots are
  internal regression contracts and do not introduce new optimization behavior,
  dirty-region rendering, compositor/GPU concepts, retained display lists, or
  new artifact reuse semantics; see
  `docs/rendering/ac8-incremental-rendering-debug-snapshots.md`.
- AC9 incremental rendering performance guardrails: browser/runtime has
  deterministic CI-safe retained rendering guard tests for initial render,
  no-op repeated render, repeated viewport resize, text/content update,
  paint-only style update, layout-affecting style update, stylesheet/global
  style update, and representative in-repo page updates. These guardrails use
  existing lifecycle counters, retained dirty-state cleanup, retained artifact
  states, retained identity counts, and frame traces rather than wall-clock CI
  thresholds. Heap-byte allocation measurement is not part of the default
  browser rendering proof; see
  `docs/rendering/ac9-incremental-rendering-performance-guardrails.md`.
- Milestone AC retained rendering runtime foundation closeout: browser/runtime
  now has documented retained rendering purpose and scope, subsystem ownership
  boundaries, retained versus rebuilt state, retained state lifetime, retained
  identity invariants, dirty-state propagation, deterministic work-plan
  derivation, style/layout/paint artifact reuse rules, conservative fallback
  behavior, internal debug/regression snapshot surfaces, regression test
  surfaces, performance guardrails, known limitations, and future extension
  points. This marks Milestone AC complete only as a retained runtime
  foundation and does not claim compositor/GPU layers, full dirty-region
  rendering, selector dependency invalidation, CSS containment, HTML parser
  conformance, JavaScript/event-loop invalidation, or broad WPT integration;
  see `docs/rendering/ac10-retained-rendering-runtime-closeout.md`.

Missing or incomplete:

- true minimal/subtree relayout execution and layout dependency graphs
- compositor/GPU layer architecture and scheduling
- full dirty-region rendering and partial raster invalidation
- retained display-list or scene-graph architecture beyond AC7's semantic
  paint artifact reuse
- full selector dependency invalidation
- CSS containment
- heap-byte allocation guards for browser rendering retained-state updates
- JavaScript execution and DOM bindings
- event loop, timers, microtasks, and script-triggered invalidation
- full DOM mutation APIs
- full HTML parser conformance
- broad WPT integration for rendering/runtime retained behavior
- full form submission and navigation/history/session semantics beyond
  [AR's scoped same-tab GET handoff](platform/ar11-native-form-loading.md) and
  existing navigation, fragment and back/forward machinery
- nested focus scopes, browser chrome traversal, focus-driven scrolling, and
  DOM focus APIs beyond [AR's single-document focus model](platform/ar7-native-document-focus.md)
- full security policy enforcement, including CORS, CSP, mixed-content, referrer
  policy, HSTS and filesystem access policies; AH5 supplies origin identity and
  same-origin classification, not authorization
- complete WHATWG Fetch/HTTP/response processing beyond the implemented AI
  foundation; HEAD/other methods and bodies, manual/error redirect modes,
  informational-response continuation/upgrades and broader encodings remain gaps
- HTTP/2, HTTP/3 and WebSockets
- JavaScript `fetch()` and XMLHttpRequest
- full MIME sniffing, charset determination/decoding and response applicability
- cookies, HTTP cache, storage and service workers
- authentication UI/policy and downloads/download UI
- complete streaming-body APIs/backpressure, per-resource cancellation,
  acknowledged delivery, bounded DNS/whole-Fetch deadlines, and process-wide
  resource/concurrency guardrails; existing incremental body delivery and
  cooperative generation cancellation are bounded subsets
- resource prioritization, preload and prefetch behavior
- broader document/stylesheet/image/media/font loading and navigation/history
  lifecycles, HTTP-status/range applicability and 304 cache merging; AJ/AK/AT retain
  those responsibilities. Typed handoffs and AG networking fixtures are implemented;
  Chromium networking comparison remains unsupported
- complete scheme/creation-context support and JavaScript-facing URL APIs
- broad URL/origin/addressing WPT integration beyond pinned representative cases
- resource loading for fonts, media, and broader image formats
- accessibility tree

## HTML / DOM

Current supported subset:

- AE13b2.2a typed parser fatal failures: allocation-free, extensible semantic
  identities distinguish engine invariants from parser-owned
  reservation/resource exhaustion. Construction-time known-tag bootstrap
  reservations return directly; live-session template child-storage failure
  latches first-wins in `Html5ParseSession`; facade, conformance, and runtime
  propagation is lossless. Failure-preserving patch/observation drains prevent
  empty-success substitution. Runtime fatal handling discards unpublished
  patches but does not roll back prior published batches; decode completion is
  unchanged. Coverage is limited to `KnownTagAtomStorage`,
  `KnownTagLookupStorage`, and `TemplateChildStorage`; their deterministic
  failure-injection suites execute in the authoritative CI path. Complete
  tokenizer/input allocation auditing, tree-state and patch transactionality,
  patch-mirror exhaustion, final materialization, ordinary Rust allocation
  failure, and platform-wide OOM policy remain later work.
- AE13b1 parser observation foundation: always-compiled HTML/parser semantic
  identities back exact canonical tokens, tokenizer parse errors, normalized
  positions, and payload-safe implementation diagnostics. Passive,
  independently bounded capture is exposed only through the non-default
  `html::conformance` engine-test boundary; ordinary parser APIs and output are
  unchanged. UTF-8 decoding now uses one chunk-independent constrained state
  machine. Fixture-v1 remains compatibility-only; AE13b5 activates strict
  fixture-v2 serialized diagnostic surfaces.
- AE13b2 tree diagnostics and document-mode capture: the same parser-owned
  fanout now records typed tree-construction parse errors, Borrowser
  implementation deviations, and configured tree resource limits at their
  production rules with detection-time context and explicitly unavailable
  positions. Tokenizer and tree parse errors share one occurrence sequence;
  preprocessing/tokenizer/tree implementation diagnostics share a second;
  there is no global timeline. The production tree builder is the direct
  source of in-memory `DocumentMode` capture after successful finish and before
  successful output exposure. Legacy tree strings and tokenizer-owned
  EOF-in-text-mode reporting are removed. Supported HTML void rules now own
  their actual self-closing acknowledgement step; configured insertion limits
  cannot falsely claim the retained non-void `LegacySkipPush` deviation, and
  contradictory self-closing effects propagate through the fatal invariant
  path. The finite, fail-on-incomplete legacy DOM-golden projection is isolated
  in parser-conformance test support and does not merge implementation/resource
  diagnostics. AE13b3 adds feature-gated in-memory canonical projection of the
  successfully materialized parser-created document and complete pre-drain
  semantic patch history. Tree projection is iterative and atomic under
  node-and-template-boundary structural capacity; attributes do not consume
  semantic capacity but remain fallibly allocated. Patch capture retains an operation-count prefix,
  assigns first-appearance labels, and validates retained creation history.
  These capacities are not byte budgets, and the existing parser-owned
  materializer is not claimed to be stack-independent. AE13b4 adds
  always-compiled parser-owned tree dispatch transitions
  and exact unsupported-feature observations. One central event records each
  ordinary HTML, shared-template, Text-mode, or foreign attempt; foreign
  breakout/end fallback uses a visible one-shot HTML-rules-only redispatch.
  Both surfaces independently own bounded retained prefixes, occurrences,
  drops, and passive first-observed failure. Transition capacity bounds event
  count, not retained string bytes. The exact unsupported set records six
  production omissions: repeated html/body attribute merge, repeated-body
  `frameset_ok`, same-named table-cell end-tag validation, cell close
  preparation, and caption close preparation. None of those algorithms is
  implemented by AE13b4. Full doctype classification
  conformance is not claimed. See
  `docs/html5/ae13-parser-conformance-regression-harness.md`.
- AE13b5 deterministic parser snapshots and fixture diagnostics: native
  `borrowser-html-parser-fixture-v2` bundles dispatch through an exact typed
  loader and execute supported whole Unicode-scalar tokenizer/document
  deliveries once per planned delivery. Requests union ordinary and
  delivery-specific transition surfaces; every declared delivery is
  capability-checked, unused supported deliveries do not execute, and
  incomplete observations never compare. Test support owns strict versioned
  codecs for tokens v2, diagnostics, document mode, canonical tree v3,
  canonical patch stream v3, transitions, and unsupported features, with stable
  first-record mismatch diagnostics. Fixture-v1 parsing, token-v1 acceptance,
  and scalar failure identities remain unchanged. The focused native corpus
  covers absent versus literal `null` doctype names, template contents, foreign
  namespaces, empty requested diagnostics, canonical patch order,
  delivery-specific transitions, and unsupported-feature identity. Broad corpus
  migration, external adapters, blessing, fragments, scripting, rendering, and
  public APIs remain deferred; AE13c parity and final audits are tracked below. See
  `docs/html5/parser-fixture-format-v2.md` and
  `docs/html5/ae13b5-parser-snapshot-formats.md`. Architecture-review hardening
  now uses iterative stack-safe tree writing, strict preorder/template framing,
  canonical `node-<positive-decimal>` patch labels, exact incomplete-state
  identities, single-owner v2 delivery results, injectable private test
  guardrails, one failure-spelling codec, and surface-specific snapshot types.
  Nested template paths may contain repeated complete `/contents` segments;
  lexical validation remains separate from the per-host traversal framing
  stack. Fixture-v2 sidecars receive metadata-only validation, and the v2
  runner's ordered execution phase is the sole complete-content read boundary,
  so skipped v2 fixtures read zero sidecar bytes. Fixture-v1 retains its legacy
  validation-time full read and execution-time token-sidecar reread.
  AE13b5 implementation and architecture review are complete; it is part of
  the completed AE13 parser conformance/regression harness foundation.
- AE13c whole/chunk parser parity and mandatory final audits: supported
  fixture-v2 executions now use one authoritative whole-input baseline and a
  bounded deterministic schedule of declared and representative scalar/byte
  strategies. UTF-8 scalar coordinates remain scalar ordinals; byte delivery
  preserves exact stored bytes and may split code points. Semantic aliases
  execute once with ordered origins and fixture-local ordinals; fixed strategies
  stream incrementally without boundary vectors. Every applicable canonical
  surface—tokens, parse errors, implementation diagnostics, document mode,
  tree, patches, transitions, unsupported features, and final invariants—is
  compared in fixed order, one candidate at a time. Fixture-v1 remains on its
  unchanged compatibility path. Production-owned read-only audits cover the
  decoder/preprocessor, tokenizer EOF lifecycle, insertion modes, SOE, AFE,
  template modes/diagnostic markers, form pointer, namespaces, template
  associations, complete patch drain/application, and both live/arena
  structural and arena/materialized semantic equivalence. Final-audit
  allocations are fallible typed observation-resource failures at each real
  reservation, with deterministic occurrence injection; the semantic
  traversal is iterative with one frame per active ancestor. Typed canonical
  parity runs before candidate serialization, retains one baseline without a
  deep clone, and computes boundary digests lazily through streaming SHA-256.
  AFE/live attributes use exact ordered typed equality distinct from Noah's Ark
  duplicate equality; marker ownership is marker-kind-specific, residual closed
  template markers are handled separately, and terminal tokenizer/tree-builder
  text-mode coordination is audited by the session. Explicit scalar offset
  resolution reports the fixture-harness resource site
  `scalar-boundary-execution-offsets`. The private
  trusted patch arena remains deliberately non-transactional and is discarded
  immediately on failure. Focused native fixtures cover decoder/preprocessing,
  tags/attributes, references, EOF, text modes, tables, formatting, forms,
  templates, foreign integration, and processing instructions. Fragment and
  scripting execution, external adapters, broad corpus migration, snapshot
  blessing, rendering, and public parser/DOM APIs remain outside AE13c.
- AE13d curated native parser conformance corpus: the canonical v2 corpus now
  contains focused, independently justified fixtures for the completed AE
  tokenizer, preprocessing, tree-construction, DOM, recovery, namespace,
  template, form/select, processing-instruction, and representative-document
  contracts. The coverage/provenance inventory is
  `docs/html5/ae13d-native-corpus-coverage.md`. AE13d does not add parser or
  harness behavior, full encoding detection, XML processing-instruction
  semantics, external adapters, snapshot blessing, scripting, rendering, or
  public DOM APIs. Exact documented AE13b4 unsupported identities remain
  explicit and are not treated as completed conformance.
- AE1 HTML parser ownership architecture: HTML/parser owns tokenizer input
  preprocessing, tokenizer states, typed tokens, parse errors,
  tree-construction state, insertion modes, stack of open elements, active
  formatting elements where supported, parser-created DOM construction
  semantics, document-mode ownership in the currently documented scope, and
  parser debug output. Browser/runtime, CSS, Layout, and Paint are documented
  consumers of parser-created document output and must not reinterpret parser
  internals. `PatchKey`, materialized `html::internal::Id`, and retained
  render identity remain separate identity domains; see
  `docs/html5/ae1-html-parser-dom-ownership-contract.md`. This is an
  architecture contract only and does not claim broad AE tokenizer,
  tree-builder, or parser conformance completion.
- AE2 parser-created DOM node model: HTML5 parser-created output has explicit
  document, doctype, element, text, and comment nodes; accepted initial
  doctypes materialize as `DocumentType` document children before the document
  element; document mode remains parser metadata; parser-created attributes are
  first-wins duplicate-free by semantic name, preserve stored encounter order,
  and normalize every DOM value to a string (valueless syntax is empty). See
  `docs/html5/ae2-parser-created-dom-node-model.md`.
- AE11 namespace-aware foreign tree construction: parser-created elements and
  attributes carry typed expanded names through live state, patches,
  `DomStore`, materialization, CSS, and snapshots. The HTML tree builder makes
  per-token SVG/MathML foreign dispatch decisions, owns the adjusted-current-
  node/CDATA boundary, complete pinned adjustment and breakout tables,
  integration points, self-closing acknowledgement, end-tag recovery, and
  deterministic unknown-foreign fallback. CSS preserves foreign style input;
  Layout centrally suppresses unsupported foreign box subtrees and resolves
  HTML image/text-control semantics into typed presentation metadata, preserving
  exact alternative-text and placeholder DOM strings including present-empty
  values. Layout passes exact stored image sources to Browser resource
  integration, which strips only surrounding HTML ASCII whitespace before URL
  parsing and base joining. Paint/GFX does not inspect or normalize DOM
  namespaces, names, or attributes. SVG/MathML rendering, XML
  parsing, scripting, public namespace DOM APIs, and CSS namespace syntax remain missing. See
  `docs/html5/ae11-foreign-content-tree-construction-contract.md`.
- AE12 HTML processing instructions: the current five tokenizer states produce
  a typed exact target/data token from the Data/TagOpen path; valid PIs become
  parser-created leaves through ordinary/table/template/foreign insertion,
  LiveTree, `DomPatch`, strict atomic validation, Browser `DomStore`,
  materialization, and deterministic token/DOM/patch snapshots. PI nodes retain
  DOM identity but produce no selector entry, retained render identity, layout
  box, or paint artifact. Dedicated target/data limits are explicitly additive
  hardening rather than WHATWG output. XML parsing, complete DOM PI APIs and
  pseudo-attributes, execution, stylesheet/resource behavior, public mutation,
  PLAINTEXT, frameset modes, and fragment parsing remain missing. See
  `docs/html5/ae12-processing-instruction-contract.md`.
- AE3 tokenizer foundation: tokenizer input is explicit for the current
  UTF-8/string-input scope; CRLF and lone-CR preprocessing is chunk-equivalent;
  tokenizer state, typed tokens, supported `U+0000` replacement, recoverable
  EOF diagnostics, and deterministic token debug snapshots are parser-owned
  regression surfaces. See `docs/html5/spec-matrix-tokenizer.md` and
  `docs/html5/html5-core-v0.md`. This does not claim full WHATWG tokenizer
  conformance or full byte-stream encoding sniffing.
- AE4 core static-HTML tokenizer states: data, tag open, end tag open, tag
  name, core attribute states, after quoted attribute value, self-closing start
  tag, markup declaration open, supported comments, bogus comments, and
  supported doctypes are implemented/formalized for the declared Core-v0
  subset. Valueless tokenizer attributes normalize to empty DOM strings,
  self-closing flags are emitted, malformed common markup records deterministic
  tokenizer-owned parse-error details, EOF recovery is deterministic, and
  representative whole-input/chunked tokenizer snapshots cover the supported
  subset. See `docs/html5/spec-matrix-tokenizer.md` and
  `docs/html5/html5-core-v0.md`. This does not claim full WHATWG tokenizer
  parity, JavaScript/script execution semantics, resource loading, or full DOM
  APIs.
- AE5 character references and special text parsing modes: tokenizer-owned
  character-reference decoding now has explicit Data text, AttributeValue, and
  RCDATA contexts for the declared Core-v0 subset. Supported named references
  are limited to the active minimal semicolon-terminated set, numeric decimal
  and hexadecimal references recover deterministically, unsupported or malformed
  references remain literal with tokenizer-owned diagnostics, and RAWTEXT plus
  script-data preserve entity-looking text literally. `title`, `textarea`,
  `style`, and inert `script` text modes remain integrated with tokenizer
  controls, text-mode close matching, EOF recovery, and parser-created DOM text
  nodes. Script content is represented as inert text only; AE5 does not add
  JavaScript execution, parser blocking, external script loading,
  `document.write`, event loop behavior, DOM runtime APIs, or resource loading.
- AE6 core tree construction: the HTML tree builder now has explicit
  `Initial`, `Before html`, `Before head`, `In head`, `After head`, `In body`,
  `After body`, and `After after body` insertion-mode handling for the normal
  static-document subset. Parser-created document, doctype, `html`, `head`,
  `body`, generic body elements, text, and comments are constructed through the
  existing tree-builder state machine and stack of open elements. Missing
  `html`/`head`/`body` shell structure recovers deterministically with
  regression-visible parser diagnostics in fixtures, and comments/text around
  document structure are covered by stable DOM snapshots. AE6 does not claim
  full tree-construction conformance, table-family modes, templates, framesets,
  foreign content, scripting, DOM APIs, navigation, resource loading,
  CSS/layout/paint behavior, or rendering integration changes.
- AE7 body-mode recovery: `In body` now has a documented parser-owned recovery
  subset for common malformed body content. Supported behavior includes
  implied-end-tag generation for `p` and `li`, paragraph auto-close before the
  documented block-start set, nested/open `p` recovery, unmatched `</p>`
  recovery by inserting and closing a parser-created missing `p`, sibling
  `li` recovery, deterministic parse-error diagnostics, and preserved
  supported AFE/AAA interaction for the existing formatting-element set. See
  `docs/html5/ae7-body-mode-recovery-contract.md`. AE7 does not claim full
  WHATWG `In body` conformance, full implied-end-tag coverage, full list
  parsing, table/select/template expansion, visual formatting behavior, or
  CSS/layout/paint changes.
- AE8 specialized table tree construction: the HTML tree builder now has a
  documented parser-owned table construction subset for supported static table
  markup. Supported behavior includes explicit `InTable`, `InTableText`,
  `InCaption`, `InColumnGroup`, `InTableBody`, `InRow`, and `InCell` modes;
  parser-created `table`, `caption`, `colgroup`, `col`, `tbody`, `thead`,
  `tfoot`, `tr`, `td`, and `th` nodes; implied `tbody`/`tr`/`colgroup`
  construction; table-specific scope and stack-clearing helpers; table-cell
  AFE markers; pending table-character-token buffering and EOF flushing; and
  foster parenting as adjusted insertion-location selection before insertion.
  Its deterministic mismatched-cell substitute does not implement the
  same-named `td`/`th` end-tag guard, and cell/caption closure omits the required
  implied-end-tag/current-node preparation; AE13b4 reports those exact gaps.
  See `docs/html5/ae8-specialized-table-tree-construction-contract.md`.
  AE8 does not claim full WHATWG table conformance, table layout, CSS table
  formatting, select/template table branches, foreign-content table behavior,
  form behavior, accessibility table semantics, JavaScript, resource loading,
  or full DOM APIs.

- AE9a parser-owned form tree construction: the supported HTML tree builder
  owns stable form-pointer state, exact stack-only form removal, current
  InBody/InTable form recovery, parser-created input/textarea/button/fieldset/
  keygen behavior, and textarea initial-LF suppression. Browser textarea
  seeding no longer repeats parser source-character normalization.
  [AR](platform/ar12-native-interaction-closeout.md) covers the scoped runtime
  behavior after tree construction. Global self-closing conformance remains
  separate parser work.

- AE9b current select tree construction: full-document `select`, `option`, and
  `optgroup` tokens now use current InBody rules and existing table delegation,
  with select as a general-scope boundary, option/optgroup in the supported
  implied-end subset, a corrected shared 83-name HTML special taxonomy, a
  one-pass generic end-tag special-barrier scan, select-aware input/HR recovery,
  and conditional adjusted foster locations. Exact pinned WPT `.dat` cases and
  local DOM/patch/error/state/limit/fuzz evidence cover the static parser tree.
  No historical select mode, runtime selectedness/value/control semantics, or
  repository-wide deprecated-insertion migration is included. See
  `docs/html5/ae9b-current-select-tree-construction-contract.md`.

- AE10 template tree construction: ordinary full-document `template` parsing
  now uses typed parser-created `TemplateContents` fragments with stable
  identity and an atomic host association, an owner-aware template insertion-
  mode stack, shared start/end dispatch, template-aware adjusted/foster
  insertion, semantic reprocessing progress, and depth-decreasing EOF
  recovery. Parser/debug/materialization surfaces preserve contents while
  active CSS/resource/text/form/layout/retained/Paint paths remain inert.
  Exact pinned WPT `template.dat` adaptations and local DOM/patch/error/parity/
  fuzz/pipeline evidence cover the declared static subset. See
  `docs/html5/ae10-template-tree-construction-contract.md`.

- AE13e canonical external-fixture closeout: the parser conformance harness
  now has a version-independent normalized fixture execution model, a
  validated fixture-v3 provenance boundary, a small exact pinned WPT .dat
  adapter proof, explicit count-strength parse-error expectations, default-
  deny capability classifications, and a read-only check/explicit update
  workflow. Normal CI runs the native corpus and the small external subset;
  correctness-owned extended CI additionally runs the existing whole/chunked
  token and DOM parity corpus through the same production parser and canonical
  observation paths. The cumulative AE13 parent architecture review is
  complete, and `make ci` plus
  `make test-html5-external-fixtures-extended` both pass. This closes
  only the scoped static tokenizer/tree-construction/parser-created-DOM
  conformance foundation. Complete html5lib, WPT, HTML, DOM API, scripting,
  event-loop, navigation, resources, and rendering conformance remain gaps.
  See `docs/html5/parser-fixture-format-v3.md` and
  `docs/html5/ae13e-external-fixture-and-snapshot-workflow.md`.

- AE14 HTML parser foundation closeout: the canonical Milestone AE inventory
  audits AE1–AE13 plus independently scoped AE9a, AE9b, AE9c, the AE13b parent
  and its AE13b1–AE13b5 slices, and AE13a/AE13c/AE13d/AE13e
  slices against their actual GitHub acceptance criteria, contracts,
  production paths, tests, snapshots, parity, invariants, and downstream
  materialization evidence. The closeout preserves the six explicit
  `TreeConstructionUnsupportedFeature` limitations rather than implementing
  them, records the AE12 processing-instruction path, and documents the
  parser/test-support/runtime/rendering ownership boundary. `make ci` and the
  existing correctness-owned `make test-html5-external-fixtures-extended`
  lane pass. Milestone AE is closeable with documented out-of-scope gaps as a
  static HTML tokenizer/tree-construction/parser-created-DOM foundation, not
  complete HTML, DOM, forms, SVG/MathML rendering, JavaScript, resources,
  navigation, event-loop, html5lib, or WPT support. See
  `docs/html5/ae14-html-parser-foundation-closeout.md`.

Missing or incomplete:

- full byte-stream encoding sniffing, charset detection, BOM switching, and
  legacy encodings
- full WHATWG character-reference edge parity and default full named-entity
  table activation beyond the active Core-v0 `MVP_PARTIAL` subset
- full WHATWG tokenizer state coverage and edge-case parity beyond the
  supported AE/Core-v0 tokenizer subset
- full WHATWG tree-construction coverage beyond the documented AE6, AE7, AE8,
  AE9a, AE9b, and AE10 static-document, body-recovery, table, form, current select,
  and ordinary template
  subsets, including
  advanced insertion modes and malformed-markup recovery outside the documented
  Core-v0 scope
- repeated html/body attribute merging and repeated-body `frameset_ok`;
  same-named table-cell end-tag recovery and complete cell/caption close
  preparation (observed exactly by AE13b4, not implemented)
- full DOM API surface
- public DOM `DocumentType` API exposure
- script integration
- form algorithms beyond current control-state support
- full editing/contenteditable behavior
- public template DOM APIs, fragment parsing, cloning/adoption/owner-document
  behavior, custom elements, declarative shadow DOM, and general shadow DOM

## How To Update

When a feature lands:

1. Remove or narrow the item here.
2. Link to the relevant contract doc if the behavior is subtle.
3. Keep this file short; move detailed rules to subsystem docs.

## Focused Conformance Tooling (AG1–AG9)

AG9 consolidates the existing infrastructure and developer workflow without
changing engine behavior, fixtures, independent expectations, comparison families,
suite membership or execution backends. The supported claim is:

> Borrowser has focused deterministic conformance infrastructure for its current
> static HTML/CSS scope and can compare selected behavior against Chromium.

| Dimension | Achieved scope and remaining boundary |
| --- | --- |
| Available infrastructure | Dedicated embedded/discovered fixture harness, explicit eligibility and expectation metadata, production Borrowser execution, pinned local Linux Chromium capture/comparison, optional existing AG4 disposable Linux runner, deterministic reports and fixed CI/extended suites. |
| Supported observations | Committed DOM structure; selected computed `color`, `background-color`, `font-size`, `display`; selected direct DOM-backed fixed-block border boxes; guarded opaque sRGB canvas sample; one direct present-target background-color match/mismatch relationship. AG5/AG7 domains remain authoritative. AH9 additionally provides local-only URL/origin/addressing observations and snapshots; Chromium addressing capture/comparison remains unsupported. |
| Verified behavior | Original six fixtures have independent PASS results and 34 equal cross-engine fields in retained native Linux qualification. The seven-case CI suite executes eight documents and compares successfully; extended has eleven cases/twelve executable documents. Evidence provenance and fresh-vs-historical limits are linked below. |
| Known mismatches | `wpt/rgb-alias-p6` and `wpt/rgb-comments-p6`, both test and reference roles, differ at `style:#p6/background-color`: Borrowser `[0,0,0,0]`, Chromium `[10,150,50,255]`. These are existing CSS functional-color gaps, not missing harness infrastructure. Correct independent expectations remain XFAIL; scoped relationships can be satisfied despite those differences. |
| Unsupported tests/assertions | Two JS/testdriver cases are excluded before execution. The two runnable imported RGB cases retain unsupported original full visual assertions and aggregate INCOMPLETE. Extended local exit is 3; comparison exit is 1. Aggregate and independent results are separate. |
| Platform limits | Native Linux x86-64 is the supported local Chromium backend. macOS Chromium remains withdrawn; macOS Borrowser-only execution and the separately qualified AG4 controller retain their existing scope. AWS evidence is historical, not fresh AG9 live qualification. |
| Remaining compatibility gaps | Broad WPT compliance, general CSS/layout/paint compatibility, visual/screenshot equivalence, GPU/text-rendering validation, page JavaScript, DOM scripting, WebDriver and unsupported platform APIs remain outside this infrastructure's claims. |

The [conformance guide](../crates/conformance/README.md) now connects fixture
authoring/classification, production execution, optional comparison, result
interpretation and investigation. Its [AG9 evidence record](../crates/conformance/README.md#ag9-closeout-evidence)
distinguishes fresh local checks from retained qualification. Historical entries
below retain their original source identities and limitations; they are not
additional uncompleted AG issues.

AG8's native Linux [run 40067542665, attempt 1](https://github.com/joris97jansen/borrowser/actions/runs/40067542665)
qualified commit `66cc60339b0950f791f4cafed81f17fc33305396`, tree
`06e42ff58e2049eafc0db1bc9c6996605834484d`, subsequently merged unchanged as
`d883e006ae84bbd4f6c47ba993491340ff12f7b0`. During AG9, retained artifact hashes,
the ten explicitly executed browser qualifications and thirteen composition
scenarios were verified against that exact baseline. This supports the unchanged
comparison implementation; it does not qualify the final AG9 tree or its later
CI preparation change. No new live AWS qualification is claimed.

Fresh AG9 macOS checks passed the 29 targeted integration tests, six production
frame-observation tests, isolated fixture rebuild/source-free test and seven-case
CI suite. Extended execution retained exit 3 and its exact incomplete/unsupported/
independent-XFAIL facts. The full conformance run and `make ci` failed in nine
retained macOS native ownership helpers; a focused retry outside the execution
sandbox also failed. Formatting and all three Clippy lanes passed before CI
stopped. These failures and incomplete-cleanup diagnostics remain explicit
platform limitations; they are not converted into passing checks or fixture
exclusions. The supported Linux evidence above applies to the unchanged
implementation, not to a newly successful macOS CI run.

- AG8 adds fixed coverage-driven Borrowser-only CI (seven cases/eight documents)
  and extended (eleven cases/twelve executable documents) suites, whole-catalogue
  validation before selection, stable ordering and actionable reproduction.
  Comparison schema v3 separates aggregate Borrowser counts from existing
  independent expectations, comparison facts and relationships. Real case ERROR
  and fatal invocation failures remain separate; fatal comparison construction
  publishes no partial/fabricated cases. CI fails on regressions and keeps
  incomplete coverage/known differences visible. Chromium/AWS remain optional
  for ordinary engine CI; capture and artifact formats and production execution
  are unchanged. No engine capability or broader WPT coverage is claimed. See
  the [AG8 contract](conformance/ag8-deterministic-reporting-and-suites.md).

- The historical macOS bundle validator rejects incomplete pinned app/framework/helper
  structure; it remains test-only after the supported-platform withdrawal. Recent renderer/Crashpad executions
  against an incomplete local installation are diagnostic evidence; older bundle
  state remains unknown. Investigation-only minidump parsing is removed. This
  adds no engine behavior or compatibility claim. AG7 corrective-source Linux
  qualification completed as recorded below. See the
  [AG7 integrity record](conformance/ag7-focused-external-tests-and-references.md#macos-distribution-integrity-correction).

- AG7 embeds a deliberately small, revision/path/SHA-256-pinned WPT corpus with
  licence and attribution. Two unchanged RGB static cases use one direct match
  each; one locally authored mismatch is explicitly separate from upstream WPT
  coverage. Two JS/platform cases are classified before either engine runs.
- Relationships compare one present target's computed background-color through
  existing AG5 exact semantics. Independent expectations, per-engine relationships,
  same-document cross-engine comparisons and unsupported original full visual
  assertions are separate. No full WPT reftest PASS or browser compliance is claimed.
- Native macOS and Linux pinned Chromium confirm four RGB cross-engine differences:
  Borrowser's existing functional-color deficiency yields transparent values while
  Chromium yields opaque `(10,150,50)`. Correct independent expectations remain
  XFAIL; both engines satisfy their own scoped matches. Engine behavior is unchanged.
- AG7 validates parsed relationship/link authority without rewriting HTML, permits
  only reviewed inert metadata links, preserves resource denial and page-script
  exclusion, and binds reference bytes/roles/requests into exact capture and artifact
  correspondence. All Chromium captures and cleanup still precede Borrowser workers.
  Data-driven authoring and copied-executable execution remain. See the
  [AG7 contract](conformance/ag7-focused-external-tests-and-references.md).
  Both roles retain raw capture evidence separately from scoped projections;
  malformed color payloads/expectations are errors before KnownFailure handling.
  Fixed initial-corpus counts do not constrain catalogue expansion. Required native
  Linux qualification and applicable CI passed for the recorded implementation;
  see the [AG7 qualification record](conformance/ag7-focused-external-tests-and-references.md#qualification-record-2026-10-21).
  Native macOS Chromium execution is temporarily unsupported: whole-UID ambient
  inspection is not an acceptable availability contract, and a controlled
  detached Crashpad late spawn invalidates final-snapshot cleanup completeness.
  Local capture rejects before allocation/fork/workers. Fail-closed ownership
  and historical evidence remain; no rendering incompatibility or risk waiver
  is claimed. Restoring support requires the separately proposed Platform
  Runtime Hardening work. Linux x86-64 is supported and authoritative.
  Historical shutdown/composition causal gaps remain unresolved; withdrawing
  the execution backend does not reconstruct or waive them.
  The mandatory EOF drain now shares the existing absolute capture budget;
  historical causal gaps remain explicit. AG7 completed in merged PR #1436 after
  native Linux run 39925036784/1 and applicable CI passed for integrated tree
  `822c20cd0a9ad06eae4511ab5524d773f02e6c0d`; see the
  [completion record](conformance/ag7-focused-external-tests-and-references.md#completion-record-2026-10-23).
  That baseline evidence does not qualify later AG8 changes. No new live AWS qualification is claimed.

- AG6 adds build-time deterministic fixture discovery, strict JSON metadata,
  exact embedded inputs/expectations, and shared catalogue validation before
  selection, execution and artifact identity publication. Execution classification,
  independent known failures, per-observation unsupported coverage and cross-engine
  truth remain separate. JavaScript requirements are explicit eligibility metadata;
  page scripts stay disabled. Missing/empty discovery and malformed declarations
  fail explicitly. No runtime checkout, fixture sidecars, new engine behavior or
  broad WPT support is introduced. See the
  [AG6 contract](conformance/ag6-fixture-discovery-and-metadata.md).

- AG5 adds deterministic common projections for committed Browser DOM,
  accepted-frame computed color/background-color/font-size/display, direct
  DOM-backed fixed block border boxes, and the existing guarded canvas sample.
  Attribute ordering is canonical only in comparison; text, namespaces, child
  order and template contents remain exact. Missing nodes, absent boxes,
  zero-sized boxes, unsupported/unrequested fields and capture errors differ.
  Browser owns validity and borrowing; tooling does not recompute engine phases.
- The AG5 profile `ag5-static-phases-v1` and strict phase capture/comparison
  schemas extend local capture and AG4 ingestion together. Bounds and transport
  cleanup remain unchanged. Review-corrected native macOS acceptance passed on
  2026-10-19: 34 equal fields and six independent expectation passes. Full local
  `make ci` passed at that checkpoint, as did native macOS
  collector/CLI/guest-wrapper checks and targeted authority/validation tests.
  Final functional commit `821ef72424851da41e87192ca46d503fada592bd` passed
  native Linux x86-64 qualification in
  [run 39390972794/1](https://github.com/joris97jansen/borrowser/actions/runs/39390972794),
  including observation/fixture and lifecycle regressions, exact negative
  collector controls, the full profile, both CLI qualifications, all three
  exact guest-wrapper tests and final cleanup. Ordinary Rust (including explicit
  HTML5), credential-free and remaining applicable CI checks also passed.
  Full-profile acceptance/CLI assertions establish 2 canvas + 2 whole-DOM +
  12 style + 18 layout = 34 equal fields and six independent expectation PASS
  results; the persisted `comparison.json` is canvas-only.
  Review corrections enforce exact requested projection records before success
  classification, typed local diagnostics, explicit partial-coverage reasons,
  and mixed native DOM/target-presence consistency. Missing records are errors;
  complete structural absence remains comparable data. Real-profile assertions
  cover all 34 field identities, not just successful case statuses. These are
  tooling corrections and introduce no engine features.
  Earlier failed and diagnostics-only attempts retain their original
  dispositions; historical cleanup cause/syscall uncertainty is preserved in the
  contract. The ordinary fixed-block rendering smoke was accepted after Refresh;
  initial URL+Enter navigation failed and remains a separate pre-existing limitation.
  See the [AG5 contract](conformance/ag5-phase-comparison-projections.md).
- This is tooling coverage only: no new CSS/Layout/Paint behavior, full box-tree
  equivalence, GPU rasterization, general painting, scripting, or broad WPT/browser
  compatibility is claimed. AG5 remains one of the existing nine AG issues.
- `crates/conformance` executes discovered static HTML/CSS fixtures (initially the original six)
  through production Tab navigation, parser runtime, atomic DOM/mode publication,
  stylesheet reconciliation and rendering.
- A fixed, guarded opaque canvas-color observation has exact expected-result
  comparison and deterministic, inspectable reports. Production CSS supplies
  the background and Browser's CentralPanel presents it. The normal Layout/GFX
  frame executes, but this observation does not independently validate general
  Layout/Paint behavior or GPU rasterization.
- Execution, comparison and known-failure metadata remain distinct. PASS, FAIL,
  XFAIL, XPASS, UNSUPPORTED, SKIP and ERROR have explicit reporting/exit behavior.
  Unsupported/skipped classification is explicit metadata. Repository fixture
  discovery is implemented; automatic arbitrary HTML/CSS classification is not.
- Parser terminal outcomes distinguish parsing from network completion, Browser
  commit and frame completion; earlier publication failures cannot become success.
- AG2 adds an explicit local, pinned Chrome for Testing capture path: private
  profile, direct CDP pipes, page scripts disabled, exact fixture response,
  correlated loaded document, and an actual 640 × 480 sRGB screenshot sampled at
  physical pixel (32, 32). Identity and observations are separate from AG1
  comparison/reporting; success requires verified process cleanup. This is
  self-contained page delivery, not an OS-level network-isolation guarantee.
- The `ag2-canvas-srgb-v2` profile uses one ordinary headless target. Parsed-DOM
  eligibility originally rejected every live-document `link` element within its
  inline-only scope. Default-favicon candidates are aborted before network and
  require paired request IDs, actual abort acknowledgment and failed-load
  completion; authored resources and incomplete evidence remain errors.
  Shutdown additionally requires verified response-stream EOF after complete
  event dispatch; root exit, close acknowledgment and timeout cannot substitute
  for incoming evidence. The corrected macOS suite passed 40 tests, including
  14 isolated resource/shutdown scenarios and 43 native scenarios in total.
- macOS arm64 validation and Linux execution evidence are recorded in the
  [AG2 contract](conformance/ag2-local-chromium-capture.md), with historical v1
  evidence kept distinct. The macOS v2 suite passed 40 tests, including both
  fixtures three times, favicon/DOM policy, scripts, independent CLI records and
  native cleanup; runtime storage was empty and full local `make ci` exited 0.
  Historical hosted A/B run `38075849398` justified ordinary targets. Production-v2
  run `38110745639` passed all 39 applicable tests: exact repeated pixels,
  resource/DOM/script/CLI/EOF checks, native lifecycle and renderer sandboxing.
  Its strict artifact gate failed on a Chromium temporary directory outside
  the launch owner's subtree. The correction gives only the Chromium child a
  private inherited TMPDIR alongside profile/crash storage, checks Linux socket
  pathname capacity before launch, and preserves authoritative cleanup and the
  unchanged strict gate. Pre-fork initialization explicitly owns and closes the
  private root, preserving the original launch error and separately reporting
  artifact-removal failure with its path; post-fork removal remains conditional
  on authoritative process verification and reaping.
  The initial corrected macOS suite passed 42 tests and 48
  isolated native scenarios with empty runtime storage, including child/descendant
  temporary containment and retained-artifact/removal-failure regressions; full
  local `make ci` exited 0. The explicit pre-fork cleanup correction subsequently
  passed 43 macOS tests and 50 isolated native scenarios, including actual
  pre-fork removal success/failure with preserved primary errors and artifact
  paths. Runtime storage was empty and full local `make ci` again exited 0.
  Native Linux production-v2 qualification then passed in
  [run 38115362998, attempt 1](https://github.com/joris97jansen/borrowser/actions/runs/38115362998):
  source `665412b82c9c8edff5ac94a90580304f63b1c95b`, tested merge
  `5d39575921b5a18d1ce622345c3fdfa3a65f06e1`, Ubuntu 24.04.5 x86-64 VM,
  image `20261004.327.1`, kernel `6.17.0-1022-azure`, with the unchanged
  checksum-verified Chrome for Testing 155.0.8059.39 pin. All 42 applicable
  conformance tests and 50 distinct isolated native scenarios passed, including
  pre-fork removal success/failure, actual singleton-socket containment,
  excessive-path rejection, pidfd/subreaper/reaping and unrelated-process
  survival. Both fixtures passed three exact-pixel captures; sandbox assertions,
  favicon/DOM/script policy, stable CLI serialization and EOF-only shutdown passed.
  The unchanged strict runtime-directory gate passed with no retained entries;
  all 11 CI jobs and GitGuardian passed. The contract records exact Chromium
  provenance and evidence boundaries. Both intended platforms are now qualified
  for the corrected implementation. AG2 is integrated; the dated qualification
  records remain historical evidence for those exact trees.
- AG3 adds one integrated `--compare` invocation: all Chromium captures and
  verified cleanup precede any Borrowser parser worker. Both engines receive
  identical fixture bytes. The bounded projection is exact opaque sRGB RGB8 at
  physical pixel (32, 32), with separate engine captures/provenance and independent
  authored AG1 expectations. Equal/different/unsupported selected fields, skips,
  missing-data errors and publication failures have explicit reporting semantics;
  empty comparison cannot count as equality. It adds no direct DOM/computed-style,
  geometry, Borrowser GPU-rasterization or full screenshot comparison.
- Historical AG3 qualification on 2026-10-12 passed 52 macOS arm64 tests, including
  all six isolated composition scenarios, repeated combined CLI runs and an empty
  runtime-directory check; full local `make ci` also passed. Native AG3 Linux x86-64
  qualification was pending at that checkpoint. Those results predate the terminal
  and cleanup diagnostic corrections; historical AG2 evidence and ARM64 Docker
  did not qualify the corrected AG3 implementation.
- Corrected AG3 implementation qualification passed on 2026-10-13 for commit
  `c0f0a3fe5a386a90cc777ec339971e4c5670920a`, tree
  `cda41beb94d11cceff9ebf302bc09e1caaca5861`: **57 top-level tests** on macOS 27.0
  arm64 and **56 top-level tests** on native Ubuntu 24.04.5 x86-64, using the
  unchanged pinned Chrome for Testing 155.0.8059.39/profile v2. Each platform's
  wrappers exercised **56 native helper scenarios** and **six AG3 composition
  scenarios**, not extra top-level tests. Diagnostic failures, real authored-CSS
  sensitivity, independent combined CLI stability, default AG1 and capture-only
  AG2 checks passed. `canvas/cascade` compared equal at `[52,86,120]` with independent
  AG1 `PASS`; the full registry produced two equal fields and two `PASS` results.
  Successful runs passed the empty-runtime-directory gates; an earlier local
  environment-override mistake and diagnosed rerun remain recorded in the
  [harness qualification record](../crates/conformance/README.md#corrected-ag3-implementation-qualification-2026-10-13).
  [CI run 38349078438, attempt 1](https://github.com/joris97jansen/borrowser/actions/runs/38349078438)
  passed all 11 jobs against integration `d7479758bf5281707f774abb76698de232de5d2f`,
  with the same qualified tree. At this documentation checkpoint, implementation
  qualification is complete; final documentation-candidate CI and integration
  review remain required, with subsequent status tracked in
  [draft PR #1432](https://github.com/joris97jansen/borrowser/pull/1432).
  This records only the bounded canvas comparison; it does not claim merge or
  issue closure.
- AG4 implements the optional Python-CDK/CloudFormation disposable-host path,
  plus a shared networking/service-role/EICE CDK stack (eleven resources),
  ordinary SSH through a verified private EICE target, strict capture ingestion into AG3,
  durable operation identity, conservative cleanup-only recovery and bounded
  controller subprocess ownership. This introduces no engine semantics or new
  comparison fields. The reviewed Canonical AMI/package snapshot are pinned;
  AMI declarations are distinguished from effective storage on the fixed EBS-only
  instance type. EICE adds a private ephemeral fixed-argv helper, executable
  identity checks, authentication-safe diagnostics and bounded proxy shutdown;
  controller IAM remains external. Authentic historical direct-SSH templates
  retain deletion authority without EICE/current configuration. Command cleanup's
  2-second natural / at-most-1-second TERM / 2-second forced-finalization composition
  qualified on native macOS arm64 and Ubuntu 24.04 x86-64 for exact tree
  `ffb82ab09cfa1eb8ea7e9ec5ed4f0ba9c1bbcd23`. The latest planned forced transition
  is T0+3, with authority through T0+5. Both platforms met the T0+4 qualification
  target with complete 32+32 records; minimum cross-platform headroom was
  0.997243 s to that target and 1.997243 s to the hard deadline. All authoritative
  PGID work ends before root reaping; afterward only kernel-owned child reaping
  can establish completion. Linux run 39017456664/1 succeeded; the
  [retained qualification record](conformance/ag4-disposable-aws-chromium-runner.md#native-cleanup-timing-qualification-2026-10-17)
  gives provenance and durable evidence under `~/.local/share/borrowser/reviews/ag4/`.
  This documentation-only reconciliation produces a different Git tree and reports
  the retained qualification, not a new qualified identity. Later executable, test,
  CI-semantic or timing-source changes require review of whether fresh qualification
  is necessary; final live artifacts receive fresh source/artifact identities.
  The failed historical Linux qualification (38957426608/1) remains documented.
  Future Linux qualification publication requires separate authorization.
  Lost historical macOS timing/Chromium raw logs are summaries only. The two
  `BrowserExited` observations and reported pre-EICE reproduction remain unresolved
  and are not established EICE regressions. Those qualification notes describe
  historical checkpoints. AG4 #1387 is completed and PR #1433 is merged; AG6
  preserves the affected contracts without reopening cloud qualification or
  deploying AWS resources. AG remains at nine issues. See the
  [AG4 contract](conformance/ag4-disposable-aws-chromium-runner.md).
  The [#1473 fixture correction](conformance/ag4-disposable-aws-chromium-runner.md#executable-binding-fixture-portability-correction-1473-2026-11-17)
  replaces renamed host echo with a private executable argument recorder while
  preserving production executable binding. Native macOS and both Ubuntu ARM64
  container checks passed; native Ubuntu x86-64 and committed-source/hosted
  qualification remain outstanding. This is tooling qualification history,
  not a new engine capability or a change to historical AG4 completion.

- AG4.1 (#1446) is an implemented, natively qualified Linux command-owner
  correctness correction. For raw `ENOENT`/`ESRCH` at individual proc-stat open/read
  boundaries, the observer skips only that entry and continues the existing
  bounded scan under its deadline; this does not establish group quiescence.
  Genuine failures remain sticky, and ownership, signaling, EOF, finalization and
  reaping requirements are unchanged. This is a correctness follow-up to the
  original nine-issue AG scope recorded above, with no new browser-engine
  capability and no reopening of completed AG4 #1387. The independently reviewed
  [native red witness, run 41430207033/1](https://github.com/joris97jansen/borrowser/actions/runs/41430207033),
  demonstrated the two intended real-kernel ESRCH classification failures.
  The unchanged witnesses passed after the correction in commit
  `2b2144956563a5c0eb60c2c7344cc35fb20e4e6b`, tree
  `77a5149b4942bd350cd871abecec6fdea20a2c90`, qualified by
  [native green run 41447791680/1](https://github.com/joris97jansen/borrowser/actions/runs/41447791680).
  Real ESRCH remained recorded; ownership completed unpoisoned, a surviving group
  member returned `Executing`, and unwind teardown passed. All 26 existing AWS
  ownership scenarios, Chromium qualification and all applicable executed CI jobs
  passed. The original AH6 PR #1445 failure's syscall and PID remain unidentified;
  this evidence establishes neither its cause nor AH6 completion or merge-readiness.
  See the [AG4.1 contract and evidence record](conformance/ag4-disposable-aws-chromium-runner.md#ag41-linux-procfs-qualification-2026-11-02).
  Final documentation-candidate CI, architecture/diff review and closeability
  review remain required; this record does not claim merge or issue closure.

- A focused pinned WPT-style import/reference path is available. Broad WPT
  compliance, browser compatibility and general rendering conformance remain
  gaps. See the
  [harness README](../crates/conformance/README.md).

## AI6 redirect implementation candidate (2026-11-20)

Historical checkpoint: current merge/qualification status is recorded in the
[AI10 assessment](platform/ai10-fetch-http-networking-response-handling-foundation-closeout.md).
The original local results and earlier unrelated issue-closure explanation below
are preserved, not presented as the current implementation's completion status.

[AI6 #1126](platform/ai6-redirect-handling-limits-final-url.md) adds Fetch-owned
GET redirects (301/302/303/307/308), AH Location resolution/fragment inheritance,
original/current/final provenance, immutable entered-acquisition history and the
twenty-follow budget. Missing Location selects; empty resolves; repeated values,
invalid URLs, forbidden schemes and normalized credentials fail before following.
A private bounded byte adaptation preserves raw field bytes and escapes only
non-ASCII bytes before AH; specification issues remain open and the WPT tentative.
Intermediate readers are released unread by Fetch; retained-agent/shared-pool
controls, actual HTTP/HTTPS identities and real TLS seams qualify disposal.
Runtime/consumer tests cover final bases and original image keys.

This is an uncommitted local candidate; validation is recorded in the AI6 contract.
Current affected lanes passed 680 tests and the Browser observation lane passed
391, without failures/ignores. Full CI remains red at nine native Chromium
ownership wrappers reproduced on untouched base and candidate. All other CI
gates completed independently; no hosted or merge qualification is claimed.
Existing GitHub closure from imported rust-url history does not establish this
implementation's publication, review, hosted qualification or completion. AI7
broader failures/cancellation/timeouts, AI8 aggregate metadata, AI9 AG integration
and later cache/security/navigation capabilities remain pending with their owners.

## AI7 failure implementation candidate (2026-11-20)

Historical checkpoint: the pending-commit/CI statements below describe this
candidate's original evidence. See [AI10](platform/ai10-fetch-http-networking-response-handling-foundation-closeout.md)
for current merged-baseline qualification; the retained failures are not changed.

[AI7 #1127](platform/ai7-network-errors-cancellation-timeouts-resource-failures.md)
provides typed DNS, connection, TLS, timeout, cancellation, malformed response,
content-decoding, unsupported encoding/response, precise resource-limit domains,
redirect and honest backend/read fallback outcomes. HTTP statuses remain response
facts; acquired metadata, redirect context and delivered progress survive failure.
Typed fake fixtures use the shared lifecycle; real/backend fixtures separately
qualify mappings. Local-file reader fallback and current Browser settlement are
preserved. Narrow backend markers and blocking-boundary timeout normalization
retain concrete sources and no replay.

This is an uncommitted implementation, not issue/milestone completion. Final
committed-candidate dependency gates and complete CI remain pending a separately
authorized commit. Cancellation is cooperative and navigation-scoped; DNS is
synchronous, there is no overall fetch deadline, blocked I/O is not immediately
interruptible, and producer emission is not acknowledged delivery. Retained
cancellation records and process-wide resource/concurrency limits remain gaps.
AI8 aggregate metadata, AI9 AG networking integration, AJ/AK loader lifecycles,
AT cache work and later security/platform features remain outside AI7.

AI7 review corrections preserve caller request-body reader errors separately from
qualified destination write/flush timeouts in the maintained backend's existing
chunked and content-length copy paths. Borrowser Fetch remains GET-only. The
contextual CoreEvent error diagnostic now has independently authored literal
ordinary and pretty output and ordinary nesting; pretty nesting checks redaction
and bounds. Cancellation wording describes outer body-reader
checkpoints and the separate raw-205 loop, including intervening internal reads.
Fresh correction qualification is recorded in the AI7 contract; the earlier
candidate's native failure evidence is preserved, and final committed-candidate
gates and full CI remain pending.

## AJ5 local implementation candidate (#1136)

Canonical bounded recoverable diagnostics now have a candidate parser → runtime
terminal → Browser ownership path, plus bounded redacted parsed-document
snapshots and borrowed exact fixture observations. The existing final response
URL, origin, frozen base, parser mode and identity integration is exercised at
production boundaries. See [AJ5 contract](platform/aj5-parsed-document-and-parser-diagnostics.md)
for accounting, lifecycle, privacy, resource limits and qualification obligations.
This entry does not claim implementation approval, complete local qualification,
hosted qualification, merge or issue closure. AJ6 stylesheet dependency discovery
and full static assembly remain separate gaps. AJ4 UTF-8/BOM/meta limitations,
unsupported addressing contexts and security-policy limitations remain unchanged.

## AJ6 local implementation candidate (#1137)

Browser now has an on-demand typed authored stylesheet-candidate inventory through
the existing parsed-document observation and a bounded redacted debug snapshot.
It observes HTML links/blocks and separate AF-eligible style attributes in ordinary
parsed-tree order, retains explicit unsupported/contextual facts and AH outcomes,
and separates semantic failure from formatting omission. See the
[AJ6 contract](platform/aj6-stylesheet-dependency-discovery.md) for coherence,
identity, borrowing, resource admission, delegated AH costs and privacy guarantees.
The production loader and its addressing/attachment history remain unchanged.
Candidate-bound local qualification belongs to the external implementation review
packet; independent approval, hosted qualification, publication and closure are
not claimed. AJ7–AJ10 loading/parsing/assembly/conformance and full stylesheet-set,
media/import/security capabilities remain separate gaps.

## AJ7 local implementation candidate (#1138)

[AJ7](platform/aj7-deterministic-stylesheet-acquisition.md) implements ordered
attachment-owned fetch outcomes, raw delivered evidence, strict final provenance,
complete-response status/MIME policy, recoverable sheet failures and post-completion
runtime handoff, including empty CSS. Prepared bounded inventory publication and
independent logical body/source/fetch-metadata limits are intentional supported
subset guardrails. Local and hosted qualification status belongs to the external
candidate review packet; this entry does not claim independent approval, issue
closure or full conformance. Earlier AJ1/AI8 descriptions and qualification counts
remain historical; stylesheet HTTP applicability is now governed by AJ7. AJ8
decoding/parsing, AJ9 assembly/rendering and AJ10 resource-backed conformance remain
open, along with complete selection/media/import/security/cache/cancellation.

## AJ8 local implementation candidate (#1139)

[AJ8](platform/aj8-ordered-static-stylesheet-set.md) supplies ordered static author
inputs through the existing DocumentStyleSet. It adds canonical UTF-8-subset byte
selection/evidence, complete-body runtime outcomes/receipts, prepared host eligibility,
CSS completeness/integrity and semantic at-rule classification, correct AF and
compatibility contribution filtering, and bounded redacted passive observation.
Acquisition, installation, parse availability and participation remain distinct.
The corrected borrowed view correlates current document/attachment/CSS/fetch
identities under controlled access; its v2 redacted text uses local identities and
separates encoding selection from actual live runtime progress. Validation checks
retained-base/decoded-length histories, and parser-integrity failures identify
prospective inline versus admitted external attachments. Real internal producer
fault tests complement Browser fatal-transition tests; no broader CSS fatal policy
or additional authoritative inventory is introduced.

AJ7 logical limits and stale-event/provenance rules remain. Inactive/limited parses
retain legitimate AH8 partial authored observations. Local tests, actual loopback
workers, isolated baseline comparisons and release supervision are candidate-bound
external evidence; this entry does not claim they passed, hosted CI, issue closure,
AJ9/AJ10 completion or full stylesheet/encoding/media/import/CSSOM/security support.
AWS is not needed because AG's existing projections cannot qualify these internal
contracts. No live operations are part of AJ8. Earlier qualification narratives
remain historical; this candidate supersedes the prior missing AJ8 implementation
description without closing its review/publication gates.

Current post-merge status (2026-11-28): PR #1493 is merged and issue #1139
closed. The accepted AJ8 production commit `3b33449c66426e6e33c9809eea2a4546c1e01458`
and master merge `371c6c14063f6d4ccb12537632708f6c10dd4d29`
have identical tree `e75159ca9d8d3c3d9c5995146e978b9ac476d931`.
The earlier candidate-gate language above is historical. A separate required
Linux instrumented CSS tokenizer/parser/cascade CI qualification is being
added; it is NOT RUN until its hosted job, retained evidence and final
qualification barrier actually complete. The failed native macOS Rustup
setup remains historical and leaves macOS ARM64 instrumentation unqualified.
The hosted candidate uses the verified runner Rustup home, isolated locked
Linux dependency preparation, source-context-bound compiler evidence, owned
direct execution and fail-closed cleanup/evidence validation. These are
candidate contracts, not a completed hosted sanitizer result.

The subsequent hosted attempt on head `65a3128fa4812bc40eb60a47b1a12da5c134ade8`
completed Rustup setup and the 128-run tokenizer campaign, but parser fuzzing
found an unclosed-function boundary invariant violation (CI run 47619767981,
attempt 1). The exact input is retained as a raw and promoted regression in
the parser correction candidate. Qualification evidence v2 adds that one
separately pinned parser input while retaining all 13 original corpus entries.
The corrected candidate has not completed hosted instrumented qualification;
the prior tokenizer result cannot qualify changed parser source. The earlier
Rustup failure and native macOS instrumentation gap remain separate.

The next hosted run on `2d7d4110546e40fe30d50db8f00d40de7c26252d`
(CI run 47694889807, attempt 1) exposed deny-warnings Clippy failures and a
separate parser declaration-count invariant for a discarded selectorless rule.
Its exact 45-byte input is retained as a second raw/promoted parser regression;
the corrected candidate counts declarations only in retained qualified rules.
Qualification evidence v2 now pins both parser regressions, with effective
initial counts 5/7/3 and the original 13 corpus inputs unchanged. Fresh hosted
L2, parser-dependent L3 and all-three-target L4 qualification remain pending;
neither previous partial tokenizer result qualifies this corrected source.

Current instrumented CSS status (2026-12-07): PR #1494 merged. Its PR-head
[run 47788138064](https://github.com/joris97jansen/borrowser/actions/runs/47788138064)
and master-merge
[run 47800494204](https://github.com/joris97jansen/borrowser/actions/runs/47800494204)
reported successful hosted instrumented qualification and final barriers for
their qualified source. The earlier failed/partial attempts remain historical.
No independent full log/artifact audit or native macOS ARM64 sanitizer
qualification is claimed.

## AJ9 accepted static page assembly (#1140)

[AJ9](platform/aj9-static-page-assembly.md) adds a borrowed accepted-frame
certificate and bounded, redacted structured and snapshot evidence through the
existing production loading, AJ8 ordered stylesheet, AF computed-style and AC
retained render path. It distinguishes settled inputs from accepted final
assembly, current computed style from conservative future-invalidation metadata,
and semantic layout/paint/output evidence from mere acceptance flags. Its
actual-worker loopback cases and source-bound local receipts belong to the
external review packet. AJ9 merged at
`5e386812655bf85fda93a4a13464f23c7bb15928`. The
[merged baseline run](https://github.com/joris97jansen/borrowser/actions/runs/48104786872)
reported successful debug, optimized and aggregate qualification. Issue #1140
is closed. No full media/stylesheet-set semantics, recursive
imports, scripting, CSSOM, physical presentation or readiness events are
claimed. AWS is not needed for AJ9.

## AJ10 resource-backed conformance candidate (#1141)

The [Milestone AJ closeout](platform/aj10-static-page-assembly-closeout.md)
describes the implemented bounded static HTML/CSS lifecycle, links its owner
contracts, and records the fourteen-case Borrowser-only AG corpus. The corpus
covers response, decode, committed DOM/addressing, stylesheet discovery and
order, supported recovery, computed style and accepted retained render evidence.
Resource-backed Chromium/AG4 parity is deferred. Hosted AJ10 qualification,
publication, and issue and milestone closure remain pending.

Image loading and decoding, fonts, media, preload/prefetch, cache/cookies,
CORS/CSP/mixed-content, full navigation/history and browsing contexts,
forms beyond [AR's native subset](platform/ar12-native-interaction-closeout.md),
JavaScript and parser-blocking scripts, document.write, dynamic DOM, service
workers, the full event loop and document readiness/events remain gaps. The
closeout also records the deliberately limited encoding, stylesheet media/import,
selection, CSSOM and presentation support.

## AK1 image and media resource loading architecture (#1142)

The [AK1 contract](platform/ak1-image-media-resource-loading-contract.md)
defines logical ownership, current attachment and resource lifetime, failure
and resource limits, and the Layout/Paint handoffs. This is architecture-only
progress. At AK1 the production path loaded, decoded, and drew a limited
HTML `<img src>` subset. AH8 observes authored CSS URLs. The effective CSS
image-loading subset is empty at this base.

AK2–AK7 cover discovery, supported selection, typed acquisition, bounded
static raster decoding, density-aware intrinsic metadata and normal-flow
image sizing. AK8 adds basic painting and AK9 adds static video posters and
deferred media references. AK10 adds dedicated fixture coverage.
AK10 must recheck the effective CSS subset, obtain explicit owner
acceptance of the conditional CSS criterion if it stays empty, and require
effective discovery and loading evidence if a supported URL image property
exists. Cache policy, media playback, and compositor/GPU integration remain
deferred.

## AK2 HTML image candidate discovery (#1143)

The [AK2 contract](platform/ak2-html-image-candidate-discovery.md) records
passive discovery from the committed HTML DOM and AH base. The ordered inventory
preserves authored image fallback, supported srcset syntax, picture source
prefixes, and typed AH outcomes. It includes descriptorless and density
candidates and exact width-descriptor facts. Browser exposes bounded redacted
debug evidence without issuing image requests or changing existing bindings.

The [AK3 selector](platform/ak3-static-image-candidate-selection.md) consumes this
inventory. The AH7 authored inventory keeps its existing occurrence scope.

## AK3 static HTML image selection and unissued jobs (#1144)

AK3 introduced density selection at a fixed DPR of 1.0, with a bounded
picture prefix, unconditional media support and bare PNG/JPEG type hints.
The typed result preserves selected addressing failures. Eligible jobs are
ordered and unissued, and the Browser debug snapshot explains the decision
with redacted evidence. AK4 consumes the jobs on accepted
publication. Passive selection remains independent of issuance.

## AK4 image fetch results (#1145)

The [AK4 contract](platform/ak4-image-fetch-results.md) covers acquisition
through AI, frozen request and owner context, entered redirects, selected
response metadata, complete bounded bytes and recoverable failure evidence.
Eligible HTTP error bodies survive and declared MIME is advisory. Browser
bounds concurrent work and retention, exposes redacted diagnostics and keeps
AJ9 assembly independent. Winning HTML img src and eligible AK9 video poster
attachments grant presentation. AQ7 adds established responsive owners.

## AK5 static image decoding (#1146)

The [AK5 contract](platform/ak5-image-decoding.md) defines Browser's typed
decoder, selected-response MIME and XML policy, static PNG and restricted
baseline/progressive JPEG profiles, bounded serial work, pixel retention and
redacted outcomes. GIF, WebP, SVG, APNG and other profiles remain unsupported.
The JPEG backend permits some entropy recovery. Full color management and
orientation handling remain open.

AK9 reuses these decoders for posters. AK10 covers success and rejection.
AQ7 covers scoped widths, sizes and picture media. CSS image loading remains open.
This entry makes no milestone or CI qualification claim.

## AK6 image intrinsic metadata (#1147)

The [AK6 contract](platform/ak6-image-intrinsic-metadata.md) covers per-owner
density correction, exact raster ratios, bounded integer dimension attributes,
picture source provenance and fallback evidence. A shared decode can supply
different natural sizes. AK7 consumes the per-owner projection.

## AK7 image replaced-element sizing (#1148)

The [AK7 contract](platform/ak7-image-replaced-element-sizing.md) describes
CSS dimension hints, independent natural and authored ratios, unavailable
image defaults, inline and in-flow block sizes, retained invalidation and
bounded sizing diagnostics. Percentage heights still need a definite basis.
Full broken-image rendering, advanced flex and positioned sizing, object-fit
and object-position, broader image display and dedicated cross-engine fixtures
remain open. This entry makes no milestone or CI qualification claim.

## AK8 decoded image painting (#1149)

The [AK8 contract](platform/ak8-image-painting.md) covers entitled HTML
img src textures, full content-box fill and clipping, ordered inline and
block drawing, bounded placeholders and passive accepted-frame evidence.
Forced proportions can stretch images. Authored object-fit and
object-position remain unsupported. Full broken-image rendering, CSS image
painting, dedicated
comparison fixtures and compositor work remain open.

## AK9 static media and posters (#1150)

The [AK9 contract](platform/ak9-static-media-and-posters.md) covers static
HTML video and audio discovery, deferred media sources and tracks, and
bounded Image acquisition of video posters. Video uses its own dimension
hints and available natural poster size, with independent 300 × 150 defaults.
Ready posters draw centered and contained. Unavailable content is transparent.
No-UI audio and media fallback children generate no boxes, including with
controls or scripting disabled. Playback, controls, timed text, scheduling,
media APIs and general authored object placement remain unsupported.
AK10 covers static poster output and the absence of playback traffic.

## AK10 image and static media conformance (#1151)

The [AK closeout](platform/ak10-image-media-conformance-closeout.md) links
eight resource-backed AG cases. They cover HTML discovery, AH bases, AI
redirects and failure recovery, static PNG and restricted JPEG, intrinsic
density and ratio, CSS overrides, normal-flow Layout, basic Paint and video
poster containment. Failed ordinary images use limited placeholders and
independent fallback axes. Failed posters are transparent. Media references
remain classification-only. The fixtures pin the retrieval capability of
deferred references and check actual indexed drawing and transparent
poster fallback. Qualification and milestone closure are pending.

The candidate recheck found 35 supported properties and no effective CSS
image producer. Authored URL discovery is diagnostic. AK1 still requires
explicit owner acceptance of this empty subset for closure. A supported
producer requires actual effective loading evidence.

- AQ7 integrates scoped responsive selection. Broader sizes expressions and
  dynamic behavior remain deferred.
- AP retains authored object-fit and object-position, CSS background-image
  painting, gradients, image-set and cross-fade. Broader image formats,
  SVG image rendering and animated image playback remain missing.
- AT retains general image cache and network hardening. Lazy loading,
  preload scanning, decoding priority and scheduling remain deferred.
- AV retains GPU texture upload, display-list and compositor integration.
  Existing egui texture use and per-tab sharing cover only basic draws.
- Future media work includes audio/video playback, controls, streaming,
  timed tracks and JavaScript media APIs. Resource-backed Chromium
  comparison remains unsupported.

## AR1 forms, inputs, focus and native interaction architecture (#1217)

The [AR1 contract](platform/ar1-forms-inputs-focus-native-interaction-contract.md)
defines ownership of native control state, focus, validation, submission
handoff and retained rendering without JavaScript. The
[AR12 closeout](platform/ar12-native-interaction-closeout.md) summarizes the
implemented subset and its interaction fixtures.

## AR2 form ownership (#1218)

The [AR2 contract](platform/ar2-form-ownership.md) records ordered discovery,
nearest-ancestor and explicit `form` association for supported listed
elements, and read-only ownership diagnostics. Browser uses the resolved
owners in its existing radio groups. Parser-pointer-only association,
indirect form exposure through labels, legends and options, `object` and
`img` ownership, and progress and meter behavior remain deferred.

## AR3 typed form control state (#1219)

[AR3](platform/ar3-form-control-state.md) initializes typed control values,
checks and selections from the committed HTML tree. Current editable values
and checkedness use the document input store. Diagnostics show their state
with authored names and values redacted. AR6 adds fieldset disabled propagation.
[AR9](platform/ar9-constraint-validation.md) and
[AR10](platform/ar10-native-form-submission.md) consume live state for
validation and entry construction. Recognized input types outside the
supported subset are represented without live values.

## AR4 native text control editing (#1220)

[AR4](platform/ar4-native-text-editing.md) supports basic native editing for
text-like inputs and textarea with UTF-8 caret positions, value sanitization,
direct disabled/readonly enforcement and retained viewport repaint. Password
text is masked in Paint, and textarea supports multiline values. Full
selection APIs, grapheme-aware editing, IME, clipboard, spellcheck, undo,
DOM events, input-specific affordances and textarea submission wrapping
remain deferred.

## AR5 native control activation (#1221)

[AR5](platform/ar5-native-control-activation.md) adds checkbox and radio
activation, single-select option picking, button classification, and reset
of supported owned controls. Live results reach control diagnostics and
retained paint invalidation. AR8 and AR9 project live changes into CSS
matching and validity. Multiple-select interaction, select picker and
customizable select presentation, command and popover actions, and DOM
events remain deferred.

## AR6 form labels and fieldsets (#1222)

[AR6](platform/ar6-form-labels-and-fieldsets.md) resolves explicit and
implicit label associations, routes label clicks through native activation,
and applies disabled fieldsets with the first direct legend exception.
Grouping diagnostics expose the associations and effective disabledness.
Label-driven focus transfer, accessible names and accessibility APIs,
fieldset-specific rendering, and label pointer coverage beyond existing
layout hit regions remain deferred.

## AR7 native document focus (#1223)

[AR7](platform/ar7-native-document-focus.md) implements explicit active
element state, direct focus, deterministic tab order and document autofocus.
Focus uses effective disabledness and supported hidden/rendering facts.
Focus changes request viewport paint and expose bounded diagnostics. Cross-scope navigation,
platform-specific tab behavior, focus-driven scrolling, and DOM focus
events and APIs remain deferred.

## AR8 native state selectors and control rendering (#1224)

[AR8](platform/ar8-native-state-selectors-and-control-rendering.md) connects
live control state and focus to CSS matching and retained rendering. Layout
adds a single-line select face. Paint renders native focus, current
checkedness, editable values and selected option captions and uses scoped
disabled and readonly presentation. [AR9](platform/ar9-constraint-validation.md)
defines the supported validity selectors. `:default`, `:focus-visible`,
platform theming, select popup/listbox UI and new type-specific editors
remain deferred.

## AR9 native constraint validation (#1225)

[AR9](platform/ar9-constraint-validation.md) classifies supported controls
from committed metadata and live values, checkedness and selectedness. It
provides form validity in ownership order and fieldset validity from
descendants. CSS and the internal validation snapshot use the same results.
Supported constraints include required values, email and absolute URL
syntax, user-edited UTF-16 lengths and numeric bounds. Patterns, numeric
steps and bad-input UI, date-like states, custom errors, validation events,
validation messages and the JavaScript Constraint Validation API remain
deferred. [AR10](platform/ar10-native-form-submission.md) applies these
results at the native submission boundary.

## AR10 native form data and submission requests (#1226)

[AR10](platform/ar10-native-form-submission.md) builds ordered entries from
supported owned controls, applies AR9 validation and prepares HTTP(S) GET
and URL-encoded POST intents. AH resolves the action against the committed
document context. Multipart and plain-text POST, non-self browsing targets,
legacy form encodings, implicit submission, image and file inputs,
`dirname` entries, and textarea hard wrapping remain deferred. AR11 owns the
[document-load handoff](platform/ar11-native-form-loading.md). DOM events
and full navigation/history remain open.

## AR11 native submission and static document replacement (#1227)

[AR11](platform/ar11-native-form-loading.md) queues supported same-tab
HTTP(S) GET through AJ, preserves the active document on pre-admission
failure, and advances the AC identity domain on replacement. AG interaction
fixtures cover retained input and focus transitions through a successful
submission. POST transport, additional browsing contexts, form submission
events and full navigation/session history remain deferred.

## AR12 native interaction closeout (#1228)

[Milestone AR is complete](platform/ar12-native-interaction-closeout.md)
for native no-JavaScript forms, controls, and focus in the static renderer.
It covers committed-tree form ownership, typed control state, editing and
activation, labels and fieldsets, sequential focus, CSS state selectors,
scoped validity, ordered form entries, typed request preparation, same-tab
GET loading, and retained rendering updates. Two Borrowser-only AG fixtures
assert representative interaction and document replacement.

Remaining gaps:

- **Script and DOM.** JavaScript execution, DOM event dispatch, scriptable
  form APIs, full DOM focus APIs, custom elements, and shadow DOM form
  participation.
- **Form semantics.** Complete ownership and constraint validation, including
  parser-pointer-only association, `pattern`, numeric `step` and bad-input
  state, date-like controls, custom errors, and validation UI.
- **Submission and navigation.** Complete form encodings, including
  multipart, plain-text, and legacy encodings, POST dispatch, implicit
  submission, file upload, multiple browsing contexts, and full navigation
  and session history.
- **Input and editing.** File picker UI, autofill, password management,
  autocomplete behavior, IME, advanced selection APIs, contenteditable
  and document editing, drag and drop, clipboard, and complete mobile and
  native input behavior.
- **Control presentation and accessibility.** Select picker and listbox UI,
  interactive multiple selection, label-driven focus transfer, full
  platform widget theming, accessible names, and accessibility platform
  API integration.

## AQ2 rendering environment (#1207)

Browser tracks [typed rendering environment facts](rendering/aq2-rendering-environment.md)
before frame preparation. Changes to viewport, DPR, medium and optional
target facts advance a document-local generation. AQ6 classifies retained
work by dependency. AQ7 consumes the environment for responsive image
selection. AQ9 provides a single-page print layout.

## AQ3 typed media query parsing (#1208)

CSS parses the scoped [AQ3 media query syntax](css/aq3-media-query-parser.md)
into typed lists with source-bound spans, deterministic diagnostics and stable
internal debug output. Malformed members recover as `not all`; unrecognized
media types, unsupported and unknown features, and valid deferred forms stay
distinct. `@media` retains its prelude and typed parse result for AQ4.
The typed numeric subset is nonnegative. Valid finite
negative width, height, resolution and integer color values remain deferred,
including under negation, while zero resolution is typed. Valid zero-denominator
aspect ratios and the `resolution: infinite` keyword remain deferred, including
under negation. Broader Media Queries Level 4/5 grammar and features remain open.
Dedicated semantic media-parser fuzz coverage is deferred; deterministic parser
regressions cover the AQ3 subset.

## AQ4 conditional rule activation (#1209)

CSS [evaluates media groups](css/aq4-media-query-evaluation.md) against supplied
screen or print facts. Supported dimensions, width ranges, orientation, ratios,
resolution and component depth affect active rules, cascade and computed style.
Unestablished environments keep groups inactive. Unknown or unavailable facts
remain indeterminate through negation. Incomplete queries fail collection.
Browser rejects incompatible Style and selector dependencies on the next pass.
HTML stylesheet media attributes keep AJ8 eligibility. Broader query syntax,
viewport units in queries, finer media dependency scheduling, and dedicated
semantic media fuzzing remain deferred.

## AQ5 viewport lengths (#1210)

CSS resolves [classic viewport declarations](css/aq5-viewport-units.md)
against the outer screen size and tracks inherited property dependencies.
Missing screen dimensions and print without a page-area model use declaration
fallback. Small, large and dynamic variants remain unsupported. Geometry
and fonts have bounded ranges and GFX can substitute a smaller actual font.
Root scrollbar reservation and a print viewport-unit basis remain deferred.
AQ7 covers scoped responsive image reselection.


## AQ6 retained environment invalidation (#1211)

[Retained rendering](rendering/aq2-rendering-environment.md#generation-and-invalidation)
uses typed environment reasons, CSS artifact compatibility and computed impact
to schedule Style, Layout and Paint. Equal inputs preserve settled reuse.
Screen DPR and atlas-capacity changes refresh measurement and Paint. Supplied
print facts can change media winners and shared Layout geometry. Print viewport
units keep the declaration fallback pending a first-page-area basis in CSS.
Media-dependent styles conservatively use the full supported projection.
AQ9 provides page geometry. Pagination remains deferred.

## AQ7 responsive image selection (#1212)

[Responsive HTML images](rendering/aq7-responsive-images.md) use effective DPR,
bounded static source sizes and the existing CSS media evaluator. Browser
reconciles an environment-dependent selection before Style, decodes eligible
responsive winners and preserves compatible attachment and render reuse. A
refused environment update withdraws stale responsive entitlement while
retaining verified independent attachments. Zero source-size normalization,
layout-dependent auto sizes, broader size expressions, and cache-preferential
selection remain deferred. A reselected retired URL uses the typed AK4
fallback within the current navigation generation.

## AQ8 print page context and authored page rules (#1213)

[Print targets](rendering/aq8-print-page-context.md) carry an optional validated
CSS-pixel page-box pair and an independently optional four-side margin tuple.
The same document can switch media
through the retained environment path. The page box supplies print query
dimensions and orientation. CSS preserves typed size and margin declarations
for the unqualified top-level `@page` subset and reports deferred forms.
The page walker preserves outer statement boundaries, including custom-property
recovery and inert nested rules. Local page statement overflow preserves
eligible neighboring styles. Stylesheet-wide failures withhold typed page
items and still govern attachment. Authored page
cascade, conditional/named/pseudo-page rules, and margin-box execution remain
deferred.

## AQ9 single-page print output (#1214)

[Print output](rendering/aq9-single-page-print-output.md) uses the margin-reduced
page area for Layout and the AN9 fragment projection. Paint draws a white
sheet and clips the document to the visible page area. Page-break declarations
are metadata. Multiple pages, continuation, margin boxes, running content,
page counters, named and pseudo-pages, widows and orphans, authored canvas and
page decoration, print UI and export remain deferred.

## AQ10 responsive and print closeout (#1215)

[AQ closeout](rendering/aq10-responsive-print-closeout.md) links the supported
static responsive and single-page print foundations to AG fixture projections
and deterministic Browser regressions. Remaining gaps include:

- Complete Media Queries Level 4/5 grammar and features, including user
  preferences, pointer and hover input capabilities, scripting, and additional
  ranges and values. HTML stylesheet `media` admission, CSSOM media APIs,
  JavaScript media APIs such as `matchMedia()`, and ResizeObserver remain open.
- A complete dynamic viewport model, distinct small, large and dynamic
  viewport units, a print page-area basis for viewport units, and browser
  device emulation. Container queries and style queries need their own
  containment, dependency and invalidation model.
- Full responsive image compatibility, including broader `sizes` grammar,
  layout-dependent `sizes=auto`, additional formats and UA selection policy.
- Full paged media and print UI, including authored page cascade and decoration,
  named and pseudo-pages, page counters, margin boxes and running headers or
  footers, and print preview and export. Complete fragmentation still needs
  page continuation, break selection with widows and orphans, page floats,
  and repeated fixed-position content.

## AL2 box generation (#1153)

[Display-driven box generation](rendering/w3-display-to-box-generation-behavior.md)
uses computed display and a shared subtree-suppression decision. Suppressed
standalone roots expose empty structural geometry without a source hit or Paint
output. A directly or ancestrally suppressed canvas contributor supplies no
author color. The viewport uses its white fallback when no eligible color
remains. [Anonymous runs](rendering/w4-anonymous-box-generation-supported-subset.md)
ignore positioned children during parent-flow grouping and preserve collapsed
separators, generated order and positioned metadata. Ordinary flex, inline-block,
list-item and the current replaced-element subset remain supported. At AL2,
`contents`, standalone `flow-root`, grid, table display and multi-keyword
syntax used the supported cascade winner or effective default.
[AO](#advanced-layout-systems) adds Grid, table display and advanced
multi-keyword display support. Final positioned placement, contextual
blockification, expanded anonymous fix-up and broader canvas propagation
were outside the AL2 scope.

## AL3 effective anonymous runs (#1154)

[Anonymous block generation](rendering/w4-anonymous-box-generation-supported-subset.md)
omits direct text segments consisting entirely of empty or collapsible text
before geometry, using the existing Layout ASCII collapse set. Surviving
segments keep source text and their existing absolute and fixed child order.
Ordinary nested block containers normalize independently. Native atomic button
label descendants keep legacy generation. Authored `white-space` modes,
broader line-edge processing, mixed ordinary inline-block interiors, and full
block-in-inline splitting remain deferred.

## AL4 normal-flow block layout (#1155)

[Block layout](rendering/w6-block-formatting-context-foundations.md) uses
explicit formatting-context membership, typed containing-size input, and one
block placement pass for document and element containers. AL3 anonymous
wrappers advance alongside ordinary blocks. Layout exposes all four box
rectangles and keeps the existing overflow clip and adjacent-sibling margin
collapse subset. A percentage block-child height uses a definite parent
content height, with an auto-content fallback when its basis is indefinite.

With [AN3](rendering/an3-containing-block-resolution.md), a supplied viewport
height is a definite basis for supported root percentages. Percentage
margins and padding, automatic horizontal margin distribution,
`box-sizing`, CSS min/max-height, and percentage height in the specialized
replaced and flex sizing paths remain deferred. Full BFC auto extent for
overlapping margins remains future work.
CSS computes `float` and `clear`. AN7 implements supported float placement
and avoidance. AN8 implements physical clearance in the same formatting
context. Inline relative offsets, scroll-dependent sticky
offsets, full absolute/fixed placement and blockification, standalone `flow-root`,
scrolling, and per-axis overflow remain deferred. Deferred positioned
subtrees retain metadata and supply no used rectangles or clips to Paint
and retained observations.
Geometry uses the current finite `f32` coordinate range.
Large projected coordinates may lose subpixel separation.

## AN7 float placement and avoidance (#1178)

[Float layout](rendering/an7-float-placement.md) places physical left and
right floats in their enclosing block formatting context, wraps lines
within the available bands and places independent blocks beside or below
earlier floats. AK image metadata supplies floated image sizing. Anonymous
runs share their enclosing context, and nested independent contexts contain
their own floats. Layout retains exclusion geometry for line replay.
Floats inside ordinary inline wrappers, same-line placement after inline
content, complete intrinsic sizing and CSS float paint order remain deferred.

## AN8 clearance and float/block interaction (#1179)

[Clearance](rendering/an7-float-placement.md#an8-clearance) positions
in-flow blocks and floats below the relevant earlier float margin boxes.
Layout records the signed amount and isolates float queries by formatting
context. Logical `clear`, full float-aware parent margin recomputation and
clearance on inline-level content remain outside the supported subset.

## AL5 vertical margin collapse (#1156)

[Block margin groups](rendering/y3-margin-collapsing-supported-subset.md)
combine sibling, eligible parent/child, and collapse-through empty block
margins. Layout keeps the signed extrema until placement and exposes the
groups in the retained advanced-flow snapshot. Border, padding, generated
inline content, replaced content, and independent formatting contexts
separate the relevant edges. Full float-related margin collapse, standalone `flow-root`,
fragmentation, authored minimum and maximum heights, and bottom or through
collapse with percentage heights remain deferred. Retained inline boxes are
conservative separators even when line layout contributes no height.

## AL6 inline item collection (#1157)

[Inline formatting contexts](rendering/w7-inline-formatting-context-foundations.md)
collect source-associated text runs, collapsed spaces, paired inline box
boundaries, atomic inline boxes and AK replaced elements. Intrinsic sizing
and line-engine input read the same normalized sequence. Stable debug output
records item order and source identity for fresh and materialized Layout
output. In-flow block children nested inside an inline have an unsupported
item in the outer sequence until block-in-inline fix-up is available.

## AL7 line construction (#1158)

[Document lines](rendering/w7-inline-formatting-context-foundations.md#line-construction)
wrap at collapsed spaces and around atomic inline items, including images.
Words stay intact across style boundaries and can overflow available width.
Inline HTML `br` forces a break. Natural height, occupied line widths,
approximate baselines and break reasons come from the Layout line engine.
The line snapshot records the same ordered geometry for fresh and materialized
Layout output. Textarea retains its explicit breaks and editing ranges.

[AM6](rendering/am6-whitespace-and-text-transform.md) extends this pipeline
with authored whitespace modes and text transformation.
[AM7](rendering/am7-line-breaking.md) adds Unicode line breaking and wrapping
controls. Language-dependent segment breaks, hyphenation, bidi, vertical
writing, ruby and advanced shaping remain deferred. Prelayout of inline blocks
nested inside ordinary inline boxes still has the existing image-specific
scope.


## AL8 inline fragment placement (#1159)

[Layout inline placement](rendering/w7-inline-formatting-context-foundations.md#inline-placement)
produces ordered, source-associated text, ordinary inline, inline-block and
replaced fragments with advance rectangles, paint rectangles and absolute
baselines. Ordinary inline slices keep their outer inline edges only where the
box starts or ends. Vertical padding and borders extend paint geometry
outside the font box when needed. Replaced elements use the bottom margin
edge for baseline alignment. Layout snapshots replay these positions for
fresh and materialized boxes.

[AM8](rendering/am8-inline-alignment.md) extends these positions with
font-based baselines, authored line-height and atomic top/bottom alignment.
Last-line inline-block baselines and full inline overflow remain deferred.

## AL9 Layout, Paint and retained frames (#1160)

[Normal-flow handoff](rendering/al1-normal-flow-layout-contract.md#evidence)
uses Layout's line baselines for text decoration, ordered slices for inline
backgrounds and solid borders, and AK used size and placement for images.
Paint-only changes use current styles with retained Layout; CSS layout
impact invalidates geometry and Paint. The fixture and snapshot coverage
includes mixed content, wraps, anonymous blocks and adjoining margins.
Inline outlines, slice hit testing and general cross-engine inline geometry
comparison remain deferred.

## AL10 normal-flow layout closeout (#1161)

The [AL closeout](rendering/al10-normal-flow-layout-closeout.md) links the
block and inline contracts, Layout snapshots and AG fixtures, and identifies
where subsequent milestones extend the foundation. The
[Layout gaps](#layout) track the outstanding features and edge cases.

## AM10 typography closeout (#1171)

The [AM closeout](rendering/am10-typography-closeout.md) links the font,
whitespace, wrapping, alignment and decoration contracts, the Layout/Paint
handoff, and the four AG typography fixtures. The AG projections cover
computed font sizes and selected colors. Local regressions cover exact block
geometry, face matching and metrics, text processing, line fitting, placement
and semantic painting.

- Font acquisition and rasterization still need web font loading, host font
  discovery, full glyph and cluster fallback, variable and color font
  support, and a desktop handoff that measures and paints the same resolved
  face and glyph positions.
- International typography still needs full OpenType shaping, a HarfBuzz or
  equivalent integration, bidi, vertical writing modes, ruby, advanced
  Unicode and language-tailored line breaking, dictionary segmentation,
  hyphenation and full justification.
- Text decorations still have the propagation, stroke styles and skip-ink
  gaps listed under [CSS property coverage](#css-property-coverage). The supported origins and Paint operations
  are specified in the [AM9 decoration contract](rendering/am9-text-decoration.md).
- Document text selection, contenteditable and other document editing, IME
  for document editing, and accessibility text navigation still need
  source-to-cluster, caret and interaction contracts.
