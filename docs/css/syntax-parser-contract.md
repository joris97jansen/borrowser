# CSS Syntax Layer Contract (Milestone N)

## AJ8 parser boundary correction candidate (2026-12-06)

The structured parser now derives component stops from one parser-private index
over the validated token stream. Its iterative mixed-delimiter stack pairs a
closer only with the current opener; unmatched functions and blocks stop at the
validated EOF token. A matched component advances after its closer, while an
unclosed component advances to EOF without emitting an EOF AST value. The
index is built once, then lookahead, construction and limit recovery use the
same stops. Children are checked for source identity, UTF-8 boundaries and
parent containment before insertion; impossible internal transitions produce
an `InvariantViolation` and discard partial output. Author syntax errors and
configured limit recovery retain their ordinary diagnostics and behavior.

The exact hosted parser finding `fuzz/regressions/css_parser/unterminated-function-brace-eof`
is retained byte-for-byte. Its apparent `}` belongs to an unfinished function,
so the containing rule, declaration block and declaration extend to EOF at
byte 54. This repair changes no public Rust API or supported CSS feature.
The corrected candidate still requires fresh hosted qualification.

A later hosted parser input exposed a separate accounting error: an empty
qualified-rule prelude can cause a parsed declaration block to be discarded.
`declarations_emitted` now advances only when a checked qualified rule is
retained in the stylesheet. Discarded rules and at-rule component blocks add
zero; the inline declaration-list entry point retains its own accounting.
The exact 45-byte finding, including invalid UTF-8 bytes and its final newline,
is retained at `fuzz/regressions/css_parser/discarded-rule-declaration-count`.
Its lossy-decoded parser replay keeps ordinary syntax diagnostics and emits
neither a rule nor a declaration. The correction does not change boundary
ownership, author-error recovery or the typed internal-failure path.

Last updated: 2026-04-10  
Scope: `crates/css/src/syntax/mod.rs`, `crates/css/src/syntax/compat.rs`,
`crates/css/src/syntax/input.rs`, `crates/css/src/syntax/token.rs`,
`crates/css/src/syntax/serialize.rs`,
`crates/css/src/syntax/tokenizer/mod.rs`,
`crates/css/src/syntax/parser/mod.rs`,
`crates/runtime_css/src/lib.rs`, and the explicit syntax-layer access paths
used by tests and migration code

This document is the source-of-truth contract for Milestone N's CSS syntax
layer. It defines what the tokenizer and parser own, what malformed-input
recovery means in this engine, which parts of the current CSS stack are being
replaced, and what downstream milestones may assume.

Related downstream contract:
- `docs/css/o1-rule-value-model-architecture.md`
- `docs/css/p1-selector-architecture.md`
- `docs/css/p8-selector-model-integration.md`
- `docs/css/o8-cssom-contract-and-legacy-retirement.md`

Related code:
- `crates/css/src/syntax/mod.rs`
- `crates/css/src/syntax/compat.rs`
- `crates/css/src/syntax/input.rs`
- `crates/css/src/syntax/token.rs`
- `crates/css/src/syntax/serialize.rs`
- `crates/css/src/syntax/tokenizer/mod.rs`
- `crates/css/src/syntax/parser/mod.rs`
- `crates/css/src/cascade.rs`
- `crates/browser/src/page.rs`
- `crates/runtime_css/src/lib.rs`

## Goals

- Replace ad hoc stylesheet parsing with an explicit syntax subsystem.
- Separate tokenization responsibilities from parsing responsibilities.
- Keep parser behavior deterministic under malformed or hostile input.
- Define bounded resource behavior before the implementation grows.
- Provide a stable, explicit debug/snapshot contract for regression tests.
- Preserve the current crate boundary and current high-level browser pipeline.

## Non-Goals For Milestone N

- Full selector grammar or selector matching semantics.
- Full CSS Syntax Level 3 or CSSOM coverage.
- At-rule semantics such as `@media`, `@supports`, or `@keyframes`.
- Cascade resolution, inheritance, or computed-value logic.
- Streaming tokenization across network chunk boundaries.
  For Milestone N, `runtime_css` may continue to assemble a complete decoded
  stylesheet string before handing it to `css::syntax`.
- Byte decoding, charset sniffing, or transport concerns.

## Architecture Boundary

Milestone N keeps the current crate and runtime topology:

1. `runtime_css`
   - owns byte accumulation for external stylesheets
   - owns incremental UTF-8 assembly
   - does **not** own CSS tokenization or syntax parsing
2. `css::syntax`
   - owns CSS tokenization and parser entry points
   - owns syntax diagnostics, recovery behavior, and parser limits
   - owns stable syntax debug/snapshot output for tests
3. `css::cascade` and `css::computed`
   - consume syntax-layer output
   - do **not** reach into tokenizer or parser internals
4. `browser::page`
   - remains the high-level integration point that merges stylesheet results
     into the page state

### Current Post-N Selector Ownership

The following ownership is part of the later repository architecture, not a
Milestone N responsibility. Subsequent Milestone P work introduced
`css::selectors` as the permanent selector-specific AST/parser owner, and AF2
reconciles that architecture with the current Milestone AF contract.

`css::selectors` consumes structured `css::syntax` output and owns the
permanent selector AST/parser, selector support policy, and selector semantics.
`css::syntax` intentionally does not own a second selector AST.

## Implementation Status

Milestone N is complete.

Current repository status:
- syntax-layer input abstraction exists in code
- explicit token definitions exist in code
- source spans are bound to their owning decoded input identity
- source positions use CSS-aware line-boundary handling
- a standalone tokenizer implementation exists in code
- tokenizer diagnostics are typed and deterministic
- a structured stylesheet parser exists in code
- stylesheet parse results are syntax-layer oriented rather than
  compatibility-scoped
- declaration-block parsing is token-driven and produces structured syntax
  declarations
- deterministic parse recovery points are implemented for malformed stylesheet
  and declaration input
- syntax-layer resource ceilings are enforced for lexical token count and
  component nesting depth
- tokenizer/parser transition invariants are validated before structured parsing
- stable syntax-layer serializer functions exist for tokenizer and parser result
  types
- file-backed golden fixtures exist for representative tokenizer and parser
  cases
- browser stylesheet integration now parses through the structured syntax
  entrypoint and only projects to compatibility forms at the cascade boundary
- compatibility projection now lives in `crates/css/src/syntax/compat.rs`
  rather than defining the primary parse result
- compatibility outputs still preserve the pre-N cascade path and are not the
  normative long-term syntax tree for later milestones
- the old split-based stylesheet parser path is retired as a product/runtime
  parsing foundation

## Current Components: Retained Vs Replaced

Retained in Milestone N:
- `crates/css` as the CSS crate boundary
- `runtime_css` as the stylesheet transport/assembly runtime
- `browser::page` as the integration point for applying parsed CSS
- `cascade` and `computed` modules as downstream consumers

Replaced in Milestone N:
- naive `split('}')`, `split('{')`, and `split(';')` parsing as the real parser
- naive lexical boundary detection based on raw string splitting
- implicit malformed-input skipping without diagnostics or fixed rules
- syntax logic coupled directly to selector matching assumptions
- unstable, incidental Rust `Debug` output as the test surface

Compatibility note:
- `Declaration` remains available as a migration compatibility surface for the
  current cascade path
- `CompatSelector`, `CompatRule`, and `CompatStylesheet` remain available as
  adapter outputs for the existing cascade path during the Milestone N rollout
- those `Compat*` types are not the long-term selector/rule AST and must not be
  treated as the permanent tokenizer/parser boundary

## Tokenizer Responsibilities

The tokenizer is the first stage inside `css::syntax`.

It MUST:
- consume decoded `&str` input only
- emit an explicit token model with token kind, source span/offset, and
  normalized trivia handling
- classify structural syntax needed by stylesheet parsing:
  identifiers, delimiters, braces, brackets, parentheses, strings, numbers,
  comments/trivia, colon, semicolon, comma, at-keywords, and EOF
- be deterministic for byte-identical input
- stop at configured resource limits with a typed diagnostic rather than
  panicking or allocating without bound

It MUST NOT:
- perform selector matching
- resolve cascade order
- interpret computed values
- hide malformed-input recovery inside tokenizer-specific heuristics

Implementation note:
- tokenizer ownership is part of the N1 contract
- N2 introduces the input model, spans, and token definitions
- N3 implements the tokenizer and stable tokenization entry points

## Parser Responsibilities

The parser consumes tokens and produces syntax-layer results.

It MUST:
- expose structured entry points for:
  - whole stylesheet parsing
  - inline declaration-list parsing (`style=""`)
- define fixed recovery boundaries
- emit diagnostics through typed parser results
- preserve source order
- enforce parser invariants and configured limits
- remain panic-free for malformed CSS input

It MUST NOT:
- match selectors against DOM nodes
- compute specificity for semantic selector trees beyond what the current
  compatibility bridge still requires
- evaluate cascade precedence
- parse computed values or value semantics beyond syntax boundaries

Selector-boundary note:
- selector-related diagnostic kinds may exist in the shared syntax diagnostic
  envelope
- selector invalid-vs-unsupported classification remains owned by
  `css::selectors`
- `css::syntax` must not absorb selector-semantic parsing policy merely because
  the transport can carry selector diagnostics

## Entry Points And Expected Outputs

Milestone N's syntax entry points are now explicit syntax-layer APIs:

- `css::syntax::parse_stylesheet_with_options(input, options) -> StylesheetParse`
- `css::syntax::parse_declarations_with_options(input, options) -> DeclarationListParse`

After Milestone O's parser/model cutover, crate-root whole-stylesheet parsing
is no longer the syntax-layer default. The root stylesheet entrypoints now
produce the engine-facing model parse result. Explicit syntax-layer access
remains available through:

- `css::syntax::parse_stylesheet_with_options(...)`
- `css::parse_syntax_stylesheet_with_options(...)`
- `css::syntax::parse_stylesheet(...)`
- `css::parse_syntax_stylesheet(...)`

The parser result contract is:

- parsed output
  - syntax-layer stylesheet rules or declaration list in source order
- diagnostics
  - ordered, typed, bounded, deterministic
- stats
  - input bytes consumed
  - emitted object counts
  - total diagnostics emitted
  - whether a configured limit was hit

Compatibility wrappers remain available within the syntax layer:

- `css::syntax::parse_stylesheet(input) -> CompatStylesheet`
- `css::syntax::parse_declarations(input) -> Vec<Declaration>`

Downstream code may keep using these wrappers during migration, but they are
compatibility bridges only. New parser work must target the structured
parse-result entry points.

Current stylesheet parse shape:

- `StylesheetParse` owns:
  - bounded decoded `CssInput`
  - `CssStylesheet`
  - diagnostics
  - parse stats
- compatibility projection is explicit:
  - `StylesheetParse::to_compat_stylesheet()`
  - `css::syntax::parse_stylesheet(input)` remains a migration convenience
    wrapper

## Handoff To Milestone O

Milestone N ends at syntax-layer structure. The next stable handoff is the
engine-facing CSS rule/value model defined in:

- `docs/css/o1-rule-value-model-architecture.md`
- `docs/css/o7-parser-model-cutover.md`
- `docs/css/o8-cssom-contract-and-legacy-retirement.md`

That downstream model consumes syntax-layer output and may canonicalize names or
normalize value structure where appropriate, but those responsibilities do not
move back into `css::syntax`.

The syntax layer remains responsible for:

- source-preserving rule and declaration parsing
- component-value structure
- diagnostics, recovery, invariants, and limits

The syntax layer is not the long-term CSSOM/cascade contract. Later rule/value
work must build on syntax output rather than bypassing it or extending
compatibility wrappers into the permanent model.

Authoritative handoff rule:

- the engine-facing rule/value model must be derived from structured
  `css::syntax` output
- it must not be reconstructed by reparsing raw stylesheet text
- it must not be derived through `CompatStylesheet` or raw-string declaration
  adapters as its normative transformation path

## Known Deferred Limitations

The Milestone N parser foundation is intentionally incomplete in the following
areas:

- broader selector grammar and matching coverage remain incomplete, but
  selector-specific AST/parser ownership is resolved in `css::selectors`; a
  second selector AST inside `css::syntax` is intentionally not planned
- compatibility selector projection still exists for the current cascade layer
- at-rule parsing is structural rather than semantics-complete
- declaration values are preserved as generic syntax component values rather
  than property-specific semantic value trees
- tokenizer input is still one-shot per parse operation rather than incremental
  across stylesheet chunk boundaries

These are deferred follow-up areas, not reasons to bypass the syntax layer.

## Recovery Philosophy

Malformed CSS is recoverable syntax input, not an engine failure.

Recovery rules for this milestone:
- the parser never panics on malformed stylesheet input
- malformed constructs are skipped using explicit structural boundaries
- one malformed declaration must not discard unrelated valid declarations in the
  same block when a deterministic boundary exists
- one malformed rule must not discard later sibling rules when a deterministic
  boundary exists
- unmatched or trailing input at EOF is reported deterministically
- limit exhaustion is reported as a typed error and parsing stops in a defined
  way

Recovery boundaries for this stage:
- unexpected top-level `;` recovers by skipping one token
- unexpected top-level `}` recovers by skipping one token
- malformed qualified rules recover at top-level `;`, top-level `}`, or EOF
- malformed at-rules recover at `;`, `{`, unexpected `}`, or EOF
- declaration-level recovery uses `;`, block end `}`, EOF, and deterministic
  next-declaration-start resynchronization (`ident ... :`) when available
- EOF recovery is explicit and deterministic

Progress guarantees:
- each recovery path either advances the token cursor or terminates parsing
- malformed input must not cause retry loops on the same token
- recovery must preserve later valid sibling rules/declarations when a defined
  recovery boundary exists

## Resource Limits And Invariants

The syntax layer must remain bounded under malformed or hostile input.

Milestone N invariants:
- parser input is already decoded text
- token spans now exist as syntax-layer types
- token spans are bound to one owning `CssInputId`
- span-backed token payloads must not resolve against a different input
- source positions treat `\n`, `\r`, `\r\n`, and `\u{000C}` as line breaks
- parse diagnostics still expose byte offsets only; richer diagnostic span usage
  remains deferred until tokenizer/parser integration lands
- parser entry points are pure with respect to one input string and one options
  struct
- equivalent input and limit configuration must produce equivalent output,
  diagnostics, and snapshots
- output order is source order
- diagnostics are emitted in encounter order
- hitting a limit must set an explicit flag and emit a typed diagnostic
- tokenizer output consumed by the parser must be monotonic, source-bound, and
  terminated by one trailing EOF token
- tokenizer-to-parser token stream validation is centralized in one canonical
  boundary validator shared by structured parser entry points
- parser recovery must either advance the cursor or terminate parsing

The component-boundary repair makes an unclosed function own subsequent `;`
and `}` tokens through EOF. For the existing malformed-function CSS values
regression, this adds an ordinary `UnexpectedEof` diagnostic to the model
parse without changing specified or computed values, limit status, or the
absence of internal invariant violations. Its deterministic summary digest
changes from `8970031503912734136` to `10794484564431606556` for that
exact fixture. The immutable AJ8 six-fixture historical audit retains its old
normalized digest `17483231146213737592`; its current normalized expectation
applies only the reviewed one-fixture delta to `10470308515281452222`.
Production full-snapshot hashing and all other fixture comparisons remain
unchanged.

Milestone N limit categories:
- maximum stylesheet input bytes
- maximum declaration-list input bytes
- maximum lexical tokens emitted before the trailing EOF sentinel
- maximum emitted rules
- maximum selectors per compatibility rule
- maximum declarations per rule/declaration list
- maximum nested block/function component depth
- maximum stored diagnostics

## Testing And Debug Contract

Rust's derived `Debug` is not the contract.

The syntax layer must provide stable, explicit serializers for regression tests:
- `serialize_stylesheet_for_snapshot`
- `serialize_stylesheet_parse_for_snapshot`
- `serialize_compat_stylesheet_for_snapshot`
- `serialize_declarations_for_snapshot`
- `serialize_declaration_list_parse_for_snapshot`
- `serialize_tokens_for_snapshot`
- `serialize_tokenization_for_snapshot`
- `CssTokenization::to_debug_snapshot`
- `StylesheetParse::to_debug_snapshot`
- `DeclarationListParse::to_debug_snapshot`

Snapshot guarantees:
- snapshot output begins with an explicit format version header (`version: 1`)
- field order is explicit
- token streams serialize in tokenizer emission order
- rules serialize in source order
- declarations serialize in source order
- diagnostics serialize in encounter order
- stats use a fixed field order
- stable snapshots are based on severity, diagnostic kind, and byte offset;
  free-form human messages are intentionally excluded from the golden contract
- output uses syntax-layer-owned escaping rules rather than Rust derived
  `Debug` formatting
- output does not depend on allocator layout or Rust debug formatting details

Current golden coverage includes:
- token snapshot goldens
- stylesheet snapshot goldens
- inline declaration-list snapshot goldens
- malformed-input recovery cases

Milestone N test coverage should expand from here to include:
- hostile-input and limit-enforcement cases
- broader at-rule and nested-block syntax coverage
- additional malformed selector/prelude recovery cases

## Downstream Contract

Downstream milestones may assume:
- syntax entry points are deterministic
- syntax diagnostics are structured and bounded
- snapshot output is stable enough for golden tests
- malformed CSS does not crash the engine

Downstream milestones must not assume:
- selector matching or broad selector coverage is complete
- at-rule parsing is complete
- current compatibility structs are the permanent syntax AST
- syntax parsing performs cascade or computed-style work

## Related Next Steps And References

The remaining syntax-layer follow-ups after Milestone N are:

- [`docs/css/n2b-incremental-line-record-maintenance.md`](n2b-incremental-line-record-maintenance.md)

Selector AST/parser ownership has been fulfilled outside the generic syntax
layer by Milestone P and AF2. `css::selectors` consumes structured syntax-layer
component values and owns selector-specific AST, support policy, diagnostics,
and snapshots. A second selector AST under `css::syntax` is not planned.

Historical reference:

- [`docs/css/n2a-decouple-structured-parse-results.md`](n2a-decouple-structured-parse-results.md)
  is now subsumed by `n4-structured-syntax-ast.md`
- the original N9 selector-structure proposal is retained as historical
  context in [`docs/css/n9-selector-structure-expansion.md`](n9-selector-structure-expansion.md)
  and is superseded by the Milestone P selector architecture

Related reference for the N2 source/token layer:

- [`docs/css/input-token-model.md`](input-token-model.md)

Related reference for the N3 tokenizer layer:

- [`docs/css/tokenizer-behavior.md`](tokenizer-behavior.md)

Related reference for the N4 structured parser work:

- [`docs/css/n4-structured-syntax-ast.md`](n4-structured-syntax-ast.md)

Related reference for the N5 recovery work:

- [`docs/css/n5-deterministic-parse-recovery.md`](n5-deterministic-parse-recovery.md)

Related reference for the N6 stable snapshot work:

- [`docs/css/n6-stable-debug-serialization.md`](n6-stable-debug-serialization.md)

Related reference for the N7 hardening work:

- [`docs/css/n7-resource-limits-parser-invariants.md`](n7-resource-limits-parser-invariants.md)

Related reference for the N8 cutover/completion work:

- [`docs/css/n8-parser-contract-cutover.md`](n8-parser-contract-cutover.md)

Historical reference for the proposed selector-structure expansion work:

- [`docs/css/n9-selector-structure-expansion.md`](n9-selector-structure-expansion.md)

Related reference for the selector subsystem contract introduced by Milestone P:

- [`docs/css/p1-selector-architecture.md`](p1-selector-architecture.md)

AF5 consumes parser-model rules and declarations without changing recovery:
[`docs/css/af5-stylesheet-rule-collection-source-order-contract.md`](af5-stylesheet-rule-collection-source-order-contract.md).
`CssParseOrigin` remains parser-entry metadata and is not a cascade origin.

Related reference for the Milestone T CSS hardening threat model:

- [`docs/css/t1-css-hardening-strategy-threat-model.md`](t1-css-hardening-strategy-threat-model.md)

The [AQ5 specified length label migration](../css/aq5-viewport-units.md)
is separate from AJ8. The fixed promoted values input has a test-only
reconstruction of the pre-AQ5 summary (digest `10794484564431606556`).
It reverses only the counted specified-contract and specified-kind labels
before the historical AJ8 comparison. Production hashes the current output.
