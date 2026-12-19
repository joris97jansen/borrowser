# R8: Cascade And Style-Resolution Debug Output

Last updated: 2026-08-22
Status: historical exact-string fixture contract, reconciled and extended by AF6

AF6 keeps R8 exact-string surfaces as test fixtures but makes them delegate
candidate admission and winner selection to the shared production evaluator.
They sort references only for presentation. AF6 adds the separate bounded,
typed, versioned candidate/winner diagnostic for production triage. Cascade,
winner, and resolved snapshots advance to version 3; declaration-pipeline
output advances to version 3; integrated document output advances to version
4. AF7 advances only the integrated document output to version 5 by adding
selector-DOM-derived `inheritance-parent` provenance. See
`docs/css/af6-cascade-ordering-winner-selection-contract.md` and
`docs/css/af7-specified-value-defaulting-source-resolution.md`.

AF6's correction review narrows these unbounded exact-string surfaces to
crate-private/test-only fixtures. The arbitrary-rule-input evaluator is
unit-test-only and fallible. The integrated trace consumes the already
validated per-element input view plus the execution budget and reusable winner
workspace, avoiding input cloning, whole-input revalidation, panic-based
cascade failure, and a third declaration traversal. Production triage uses the
bounded AF6 diagnostic instead.

AF5 reconciliation (2026-08-20): R8 source labels now expose opaque stylesheet
source identity separately from typed stylesheet/style-rule source order. AF5's
bounded `rule_collection_diagnostic` is the primary pre-winner evidence for
collection, inactive/skipped rule states, declaration classification, and exact
match results. R8 remains the downstream candidate/winner/resolved-style trace.
AF5 declaration records expose bounded property classification and value text
plus source, declaration, expansion, importance, applicability, and stable
invalid-reason fields. Retained diagnostic capacities are storage-accounted,
and build/diagnostic failures use explicit labels rather than Rust variant
names. All stable serialization of bounded media, at-rule, property, and value
text visibly appends the original byte count when truncation occurred; compact
quoted output is retained only for complete text.
Because AF5 replaces vector-index/rule-ordinal labels with opaque source IDs and
typed source order, the lower cascade, winner, and resolved snapshots advance
to `version: 2`; the integrated document trace advances to `version: 3`.

This document is the source-of-truth contract for Milestone R issue 8: stable
debug output and regression coverage for cascade candidate evaluation, winner
resolution, inheritance/defaulting, and final resolved styles.

Related code:
- `crates/css/src/cascade.rs`
- `crates/css/src/cascade/contract.rs`
- `crates/css/src/lib.rs`

Related documents:
- `docs/css/r1-cascade-architecture-style-resolution-contract.md`
- `docs/css/r2-structured-cascade-inputs-candidate-model.md`
- `docs/css/r3-core-cascade-winner-resolution.md`
- `docs/css/r5-inheritance-behavior-supported-properties.md`
- `docs/css/r6-initial-default-value-handling.md`
- `docs/css/r7-structured-resolved-style-output.md`
- `docs/css/r9-cascade-invariants-supported-property-behavior-computed-style-handoff.md`

## Implemented Result

R8 provides crate-private/test-oriented exact-string surfaces for the cascade
pipeline:

- `cascade_evaluation_debug_snapshot(...)`
- `CascadeWinnerSet::to_debug_snapshot()`
- `ResolvedStyle::to_debug_snapshot()`
- `ResolvedDocumentStyle::to_debug_snapshot()`
- `resolve_document_styles_debug_snapshot(...)`

These snapshots are for regression testing and engine triage. They are not
presentation-oriented CSS serialization and they must not depend on Rust
derived `Debug` output.

## Cascade Evaluation Snapshot

The unit-test-only `cascade_evaluation_debug_snapshot(...)` traces the
arbitrary rule-input to winner portion of cascade and returns a typed
`CascadeResolutionError` for malformed fixture inputs.

It records:

- matched `CascadeRuleInput` entries
- rule source, origin, specificity, and rule order
- declaration source, declaration order, importance, property category,
  applicability, and specified value
- stable invalid-reason labels for invalid supported values and invalid
  shorthand declarations
- source-order candidates
- cascade-order candidates
- final authored winners

This is the primary surface for answering why one authored declaration beat
another.

## Style Resolution Snapshots

`ResolvedStyle::to_debug_snapshot()` remains the per-element final style
surface. It records each supported property in canonical order and makes the
source explicit:

- `winner(...)`
- `inherited`
- `initial(...)`
- `css-wide-initial(keyword=..., winner(...), initial=...)`
- `css-wide-inherited(keyword=..., winner(...))`

`ResolvedDocumentStyle::to_debug_snapshot()` records the final resolved style
for each element in selector-DOM document order.

The crate-private `resolve_document_styles_debug_snapshot(...)` is the
integrated trace. Because
it constructs an AF4b selector projection, it returns
`Result<String, StyleResolutionError>`. After successful construction, for each
element it records:

1. cascade candidate evaluation
2. winner output
3. final resolved style after inheritance/default fill
4. immediate inheritance parent selector identity, derived at the document
   diagnostic layer rather than retained per property

The integrated document-style resolution snapshot receives the explicit
`SelectorMatchingEnvironment` and records it deterministically as
`matching-environment: document-mode=<...>`. AF4a changed this integrated
surface to `version: 2`; AF5 advances it to `version: 3` for typed source
identity and order. AF5 advances the lower-level cascade evaluation, winner,
resolved-style, and resolved-document-style surfaces to `version: 2` for the
same grammar change.

This surface is intentionally verbose because it is for debugging regressions
in later cascade, computed-style, and runtime cutover work.

Selector-DOM build failure is a typed error and has no successful cascade debug
snapshot. It must not be represented as an error-only string, an empty
projection, selector no-match, unsupported selector state, or default matching
environment.

## Determinism Requirements

R8 establishes these snapshot invariants:

- every maintained snapshot surface starts with an explicit schema version;
  the version is specific to that surface rather than a blanket value for all
  R8 output
- the integrated document-style resolution surface is currently `version: 5`;
  lower cascade and winner surfaces remain `version: 3`
- [AK7](../platform/ak7-image-replaced-element-sizing.md) advances the
  resolved-style and resolved-document-style surfaces to `version: 4`.
  Effective dimension sources use `image-hint(7px)`. An independent positive
  pair adds `image-ratio: auto 7/3` for dimensions 7 and 3. The integrated
  rules-only helper receives no Browser facts and strips embedded headers.
  Declaration-pipeline versions and the bounded AF6 diagnostic stay unchanged
- output order is canonical or document-order, never hash-map order
- source identities use stable stylesheet, rule, declaration, and inline-style
  ids
- declaration values are serialized through the structured model value surface
- unsupported/custom/invalid declarations remain visible in evaluation traces
  but do not produce candidates
- invalid declaration reason labels use stable CSS-owned parser/expansion
  reason codes and are debug information only
- inherited and initial/default entries are explicit in resolved-style output
- document-level traces do not mutate the DOM
- the integrated document-style trace records the explicit matching
  environment without exposing Browser/runtime identity or DOM generation
- snapshot label grammar is a maintained contract; changes to labels such as
  `supported(...)`, `author-normal`, or `rule-input[...]` must be treated as
  contract changes, with an intentional schema-version update where required,
  and updated in docs and regression tests together

## Regression Coverage

The regression surface now covers:

- declaration filtering and candidate materialization
- source-order versus cascade-order candidate views
- `!important` override behavior
- selector specificity and rule/declaration ordering through existing winner
  tests
- parent-to-child inheritance in integrated document traces
- default/initial fill in final resolved styles
- stable document-level resolved-style snapshots

Exact string snapshot tests are intentional. They make changes to the debug
grammar explicit and force future milestone work to update the contract when
observable cascade reasoning changes.

## Non-Goals

R8 does not:

- add computed-value debug output
- make debug output optimized for runtime performance
- replace model or selector snapshot surfaces
- serialize full CSSOM or presentation-facing CSS text

## Exit Condition For This Issue

This issue is complete when Borrowser can produce deterministic snapshots that
explain:

- which declarations entered cascade
- which declarations became candidates
- how candidates were ordered
- which declarations won
- which properties inherited
- which properties defaulted
- and what final resolved style was produced

That contract now exists and is covered by regression tests.
