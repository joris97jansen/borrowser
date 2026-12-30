# AF5: Stylesheet Rule Collection And Source Order Contract

Status: implemented

Last updated: 2026-12-21

AF5 introduces the immutable CSS-owned boundary between available stylesheet
attachments and per-element cascade matching. It closes issue #1082 without
redesigning final winner selection.

AF6 now owns and implements the candidate/winner resource handoff that AF5
deliberately deferred. AF5's accepted collection arena and borrowed matched-rule
storage remain unchanged; AF6 adds an opaque validated per-element view and the
property-indexed evaluator below it. See
`docs/css/af6-cascade-ordering-winner-selection-contract.md`.

## Ownership and lifecycle

Browser owns HTML stylesheet discovery and attachment lifecycle,
`StylesheetSlotId`, resource availability, document-order slots, loading,
decoding, and recomputation orchestration. Pending, failed, and aborted slots
remain Browser state and are not CSS collection records.

CSS owns `StylesheetSourceId`, source-order coordinates, origin, namespace
matching constraints, stylesheet condition classification, rule collection,
selector matchability, declaration classification and expansion, matching,
and the matched-declaration handoff to the existing cascade pipeline.
`CssParseOrigin` is parser-entry metadata and is never converted into
`CascadeOrigin`.

[AJ6 passive discovery](../platform/aj6-stylesheet-dependency-discovery.md) reuses
CSS's effective style-attribute lookup and media subset classifier without parsing
or collecting CSS. Its authored candidate positions are not AF5 source/order or
active cascade positions, and it changes no attachment or CSS execution behavior.

The authoritative lifetime is:

```text
available ordered StylesheetCollectionInput values
  -> fallibly build one immutable RuleCollection
  -> build one selector DOM
  -> match all recomputed elements against that collection
  -> discard the collection after the style execution
```

Incremental execution and its full fallback borrow the same collection. AF5
does not retain or cache collections across passes and does not convert
stylesheet storage to `Arc`.

## Identity and order

These are distinct types and domains:

- Browser `StylesheetSlotId`: attachment identity owned by Browser;
- CSS `StylesheetSourceId`: opaque provenance identity, represented as `u64`;
- `StylesheetOrder`: sparse document/style-input order, represented as checked
  `u32`;
- `RawRuleIndex` preserves top-level positions including at-rules. Descendants
  occupy a separate range starting at the top-level count, in sheet preorder.
- `StyleRulePosition` counts all authored style rules in preorder, including
  inactive and invalid styles. Group records consume no style position.
- `DeclarationSourceIndex`: parser-model declaration position;
- `DeclarationOrder`: declaration cascade order after collection;
- `StylesheetRuleOrder`: the semantic pair `(StylesheetOrder,
  StyleRulePosition)`.

`StylesheetSourceId` never participates in precedence. Its private encoding
keeps the built-in UA source, Browser attachment slots, compatibility inputs,
and explicit in-memory inputs collision-free. URL, stylesheet text, content
equality, parse-object address, and pointer identity are not source identity.
Duplicate-content and duplicate-URL attachments remain distinct.

Browser slot IDs are stable across current source-key reconciliation within a
Browser stylesheet-set generation, including media-only metadata changes.
Changing inline text or external URL may create a new current slot; AF5 does
not claim DOM source-node or full attachment-lifetime identity. Compatibility
and in-memory IDs are deterministic for one stylesheet-input generation.
Resolved winners retain self-contained source IDs and coordinates; therefore
each supplied ID must remain meaningful for the retained resolved artifact's
lifetime. AF5 does not claim stable DOM source-node identity beyond the current
Browser stylesheet generation; AJ owns that broader attachment model.

Sparse order is preserved. If slots 0, 2, and 3 are available while slot 1 is
pending, CSS receives orders 0, 2, and 3. A later pass may receive 0, 1, 2,
and 3. Network completion order and compact active-vector position are never
cascade order.

## AH1 addressing and stylesheet base provenance

The [AH1 addressing contract](../platform/ah1-url-origin-resource-addressing-contract.md)
keeps Browser attachment identity, CSS source identity, resolved resource URL,
and future fetch/cache identity inputs distinct. Equal resource addresses must
not merge AF5 slots, compact sparse order, or make completion order authoritative.
CSS cascade origin and `CssParseOrigin` are unrelated to URL/security origins.

Future integration must carry qualified stylesheet-location provenance under
the applicable HTML/CSS integration rules, separately from the authored link
and embedding document's base. AH1 records the current HTML URL list[0] and
CSSOM first-request rules and their acknowledged integration issue; it leaves
exact redirect/location reconciliation to evidence in existing AH work. No
request or response URL is selected as a universal stylesheet base.
Embedded/inline references require their applicable environment context.
Browser retains provenance and coordinates availability; CSS owns authored
values and applicability; addressing owns URL semantics. AH1 specifies no new
collection field or API and does not claim that the current loader supplies a
qualified stylesheet-base handoff.

Current discovery/resolution helpers, slot reconciliation, decoded stylesheet
installation, cascade order, and supported property behavior remain unchanged.

## Checked representation and failures

Pass-local coordinates are compact `u32` newtypes. Every conversion from an
observed length/index is checked and every counter increment uses checked
arithmetic. The authoritative path does not use saturation, sentinel reuse,
wrapping, or unchecked narrowing. Duplicate source IDs, duplicate order,
non-monotonic order, collection-arena coordinates, configured/observed
collection limits, and explicit collection-container reservation failures are
typed `RuleCollectionBuildError` outcomes. That type is exclusive to
`RuleCollection::try_new` and helpers constructing its stylesheet, rule, and
declaration arenas. Browser and compatibility input-list construction share the
separate `StylesheetCollectionInputBuildError` boundary; all of their
coordinate, source-identity, and reservation failures become
`StyleResolutionError::StylesheetInputBuild` and are never mislabeled as
collection storage failures.

`StyleResolutionLimits` independently bounds stylesheets, all top-level rules
(including at-rules), aggregate rules including descendants, media member and
expression work, collected declaration inputs after shorthand expansion,
matched rules per element, matched declaration inputs per element, inline
style input, styled elements, and selector matching. Collection-owned vectors
use fallible reservation. This is not a promise to recover from process-level
allocator exhaustion or from every nested standard-library allocation.
Per-element matched-declaration counting is an element-level
`DeclarationInputsPerElement` limit. Inline declaration source-coordinate
preparation is a `StyleResolutionError::SourceCoordinate` execution failure.
Neither occurs while constructing `RuleCollection`, so neither may masquerade
as `RuleCollectionBuildError`. The opt-in allocation guard likewise has its own
measurement-only counter error.

Invalid and unsupported CSS are normal non-candidate states, not build
failures. Collection failures propagate through full, incremental, computed,
Browser recomputation, and debug paths. They are not converted into no-match,
empty/default style, truncation, `IncrementalUnavailable`, or silent full
fallback.

## Collection shape

`RuleCollection` owns flat private vectors for stylesheet records, collected
rules, and declaration inputs. Checked ranges connect stylesheet records to
rules and active rules to one declaration arena. The collection and its arena
are opaque outside CSS integration; public inspection flows through the AF5
diagnostic projection. Private `Vec` storage is immutable through visibility.
Semantic source/order types live in the lower cascade contract, so contract
modules do not depend on collection integration.

`CollectedRule` prevents contradictory states:

- `ActiveStyle` alone carries a parsed supported selector list,
  `StylesheetRuleOrder`, and a declaration range;
- `InactiveStyle` carries sheet or media suppression, invalid-selector, or
  unsupported-selector reason and no classified declarations;
- `SkippedAtRule` carries raw provenance and a structural classification.
  A media container contributes no declarations of its own. Its children
  have separate records and the media decision retains their enclosing gate.

Invalid and unsupported selector lists retain raw rule and style-rule
positions but contribute no declaration classification or candidates. Rules
inside a condition-inactive stylesheet likewise classify no declarations.
Parser-recovered malformed declarations that never entered `css::model` are
not fabricated as collection entries; valid neighboring model declarations
remain collectable.

Active stylesheet declarations are classified once while the collection is
built. That includes property-name state, unsupported/custom properties,
specified-value parsing, invalid-value state, shorthand expansion and atomic
rejection, `!important`, declaration order, and expansion order. Matched
stylesheet inputs contain only contract data: a self-contained rule reference,
validated rule context, exact match outcome, and borrowed declaration slice.
They neither expose the active collection rule nor own a declaration vector.
Inline style attributes remain element-local and are
parsed/classified at most once for that element's style calculation.

AF9 builds its retained selector/cascade dependency artifact from this exact
collection. Only `ActiveStyle` rules with at least one declaration classified
as `CascadeDeclarationApplicability::Supported` can contribute active
dependency records. AF9 does not reparse declarations or infer participation
from selector validity alone. Inactive invalid/unsupported/deferred rules and
active rules containing only non-candidate declarations remain diagnostic
states and do not impose an invalidation penalty. The artifact owns copied
keys and paths; it never retains `RuleCollection<'source>` borrows. See
`docs/css/af9-selector-cascade-invalidation-dependencies.md`.

## Matching and precedence

Every active selector list is matched once per target element. The exact AF4
`SelectorListMatchOutcome` is retained by the matched stylesheet input. Its
matched selector indexes and AF3 highest actual-match specificity feed the
matched declaration input, AF5 diagnostics, and existing candidate pipeline.
There is no diagnostic rematch and no specificity reconstruction from text.

AF6's `CascadePriority` compares semantic dimensions explicitly:

1. origin/importance band;
2. typed element-attached versus style-rule precedence;
3. selector specificity for style rules;
4. semantic `StylesheetRuleOrder` and declaration order for style rules, or
   declaration order for element-attached declarations.

`CascadeRuleContext` makes style-rule specificity/order and element-attached
declaration shapes distinct. Inline declarations are author-origin,
element-attached declarations. `CascadeSpecificity::InlineStyle` and
`CascadeSourceOrder::InlineStyle` no longer exist; source identity remains
provenance only. Enum declaration order, vector order, and stable sorting are
not precedence.

## Conditions and at-rules

Browser transports the exact optional raw `media` attribute but does not parse
it. CSS's current fail-closed subset is deliberately narrow:

- missing, empty, or ASCII-whitespace-only input is active;
- every other value is typed deferred/unsupported and inactive.

For internal `@media`, [AQ4](aq4-media-query-evaluation.md#conditional-collection)
evaluates AQ3 lists against supplied rendering facts. A style participates at
its authored location only when the sheet and all enclosing conditions permit
it. Without facts, conditional children stay inactive. `@supports`, `@import`,
`@layer`, CSS `@scope` and unknown at-rules remain opaque skipped records.
CSS `@scope` is distinct from the historical HTML `<style scoped>` attribute.

## Diagnostics and compatibility

`rule_collection_diagnostic` is a typed, deterministic, versioned, bounded
pre-winner surface. It reports source ID/order/origin/namespace/condition,
raw/style rule coordinates, active/inactive/skipped state, declarations,
importance/applicability/errors, and the exact AF4 match outcome/effective
specificity. Declaration records include typed supported, invalid-value,
invalid-shorthand, unsupported, custom, and invalid-name property projections;
bounded specified/preserved value text; source/declaration/expansion order;
importance; applicability; and stable invalid reasons. Record, retained
storage-byte, condition-text, at-rule-name, declaration-property,
declaration-value, and serialized-byte limits are separate from
style-resolution limits. Retained vector capacities and every retained
diagnostic string/vector are included in storage accounting. Stable error and
record serialization uses explicit labels, never derived Rust `Debug` grammar.
Every serialized `BoundedDiagnosticText` appends
`[original-bytes=<count>]` when truncated, including media text, at-rule names,
unsupported/custom property names, and declaration values. Untruncated text
keeps the compact quoted form, so shortened text can never be mistaken for a
complete source name or value.

R8 winner/resolved snapshots remain downstream test fixtures. AF6's bounded
candidate/winner diagnostic is the production-triage post-match surface and
shares the production evaluator. AF4's
selector-conformance diagnostic also remains separate. It may evaluate a
selector in a condition-inactive sheet, but serializes CSS source ID, sparse
order, condition status, selector result, and `cascade-state=inactive-condition`
so the match cannot be mistaken for cascade participation. It does not rematch
inside the AF5 production path. Neither selector nor winner diagnostics
substitute for AF5 collection evidence.

The maintained AF5 collection grammar is `version: 3`. AQ4 adds source-bound
media decisions, member outcomes, environment and parent records. Join these
to the final rule state by source ID and raw index. The earlier explicit
`skipped-at-layer` and `skipped-at-scope` labels remain stable.
Those labels describe CSS grouping at-rules; they do not describe the
historical HTML `<style scoped>` attribute.

AQ8 adds `skipped-at-page` to the version 3 skipped-rule records. Page rules
retain their source and raw-rule coordinates and occupy no element style
position. Passive stylesheet observations use the source-free `page-rule`
classification. Typed authored page items appear in the CSS model snapshot.

Allocation guards measured the accepted AF5 boundary and the corrected review
pass at 28,095,354 allocated bytes for the 1,025-entry representative style
fixture. Focused measurements record 45,334 bytes/387 allocations/5
reallocations to build a 64-rule/128-declaration arena and identical matched
input allocation (84,368 bytes/387 allocations) for one versus 64 borrowed
declarations per matched rule across 128 elements. AF6 closes the explicit
candidate/winner handoff with borrowed candidates, one reusable
registry-derived winner workspace, fallible sparse winner output, and separate
bounded diagnostic storage.

`try_attach_styles` is the typed fallible legacy projection. `attach_styles`
remains the documented non-authoritative degrading wrapper and clears stale
legacy projections on failure. Browser production styling uses neither
degrading behavior nor the legacy projection.

## Deliberate exclusions

AF5 does not add selector candidate-match indexes, compiled selectors, bloom
filters, fast rejection, style sharing, cross-pass collection caching, networking/loading,
`@import` loading, HTML media attribute evaluation, AJ stylesheet-set algorithms,
cascade layers, runtime user stylesheets, animations, transitions, CSSOM, or
new selector/property coverage. AF6 winner selection is documented separately;
inheritance/defaulting and computed-style construction remain downstream.

## AH8 effective resource base

The [AH8 candidate](../platform/ah8-css-resource-reference-discovery.md) resolves
the effective resource-base handoff above using the admitted response URL retained
on the Browser attachment. It is distinct from original-request/CSSOM-location
provenance. Authored discovery precedes collection filtering, preserves source
identities/order and makes no effective-participation claim. No base fields or
new acceptance rules are added to RuleCollection.

## AJ8 input qualification

[AJ8](../platform/aj8-ordered-static-stylesheet-set.md) supplies complete,
integrity-valid, host-eligible slot parses in sparse source order. Raw media reaches
CSS classification unchanged. The legacy parse-only compatibility slice additionally
omits media-deferred entries because it cannot carry conditions. Limited/inactive
parses remain inspectable through authored-source observation. Semantic at-rule name
conversion and `classify_at_rule` are shared CSS-owned boundaries before execution.
