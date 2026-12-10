# Borrowser Architecture 🦀🏗️  
*A clean, modular browser engine written in Rust.*

This document describes the internal architecture of Borrowser:  
how HTML is parsed, how CSS is applied, how layout is computed,  
how rendering happens, and how components communicate across threads.

The goal is clarity and educational value,  every subsystem is designed to be easy to understand, explore, and improve.

---

# 🌐 High-Level Overview

Borrowser follows a modern browser architecture:

```

HTML/CSS → Parsing → DOM → Style → Layout → Paint → GPU

```

Work is split across dedicated threads:

- **Main thread:** UI, layout, rendering
- **Networking runtime:** Streaming HTML/CSS over HTTP
- **HTML parsing runtime:** Incremental DOM construction
- **CSS stylesheet runtime:** Stylesheet byte buffering, UTF-8 assembly, abort handling, and decoded stylesheet event emission

Communication happens through a **session-aware message bus**, allowing each tab to behave like an independent browser instance.

---

# 🧱 Architectural Layers

Borrowser is organized into modular crates, each with a focused role:

```

crates/
├── core_types      # Shared IDs/types (TabId, ResourceKind, BrowserInput, …)
├── tools           # Small shared helpers/constants
├── input_core      # UI-agnostic input state + editing semantics
├── app_api         # UI-facing traits + runtime/bus glue
│
├── html            # Tokenizer + DOM tree builder
├── css             # CSS parser, cascade, computed styles
├── layout          # Block + inline layout engine and box model
├── gfx             # egui + wgpu renderer + input/paint layer (text controls, caret, hit-testing)
│
├── net             # HTTP streaming client
├── runtime_net     # Network runtime thread
├── runtime_parse   # HTML parsing runtime thread
├── runtime_css     # CSS stylesheet runtime thread
│
├── bus             # Message bus for CoreCommand/CoreEvent
├── browser         # Tabs, navigation, page state
├── platform        # Window, event loop, system integration
└── js              # JavaScript runtime (WIP)

```

Each crate is intentionally small, isolated, and testable.

As a rule of thumb: `layout` stays UI/input-agnostic, while interactive behaviors (rendering + input routing for things like text controls) live in `gfx` (e.g. `<textarea>` caret/selection helpers in `gfx::textarea`).

## AH1: logical addressing ownership

The [AH1 URL, origin, and resource-addressing contract](../platform/ah1-url-origin-resource-addressing-contract.md)
defines addressing as a logical browser-platform boundary owning URL parsing,
normalization, serialization, relative/base resolution, origin semantics,
resource-address construction, and deterministic diagnostics. HTML and CSS
produce authored references; Browser coordinates document/base state and
resource lifecycle. Networking, cache, and security policies consume normalized
addresses, identity inputs, and origins. Layout and Paint retain their existing
downstream responsibilities.

AH1 deferred physical placement. AH2 selects the dedicated `addressing` crate
below its consumers; it owns immutable `BrowserUrl` values, absolute parsing,
explicit-base resolution, typed diagnostics, normalized serialization, complete
URL equality, and content-redacted debug output. AH3 subsequently adopted the
qualified maintained `url` implementation. Its source and ureq are now Borrowser-owned non-squashed Git subtrees; [the dependency maintenance contract](../platform/ai-dependency-subtree-maintenance.md) defines source qualification, upstream integration and owner-controlled adoption. The existing `platform` crate owns window/runtime
integration and depends on addressing consumers, so it cannot serve this role
without reversing dependency direction. The
[AH2 contract](../platform/ah2-typed-url-parsing-and-diagnostics.md)
records the revised dependency-acceptance decision, retained standards failures,
and scoped validation. AH1 itself added no crate, dependency, or Rust behavior.

Browser's image-source resolution helper now uses addressing, preserving its
HTML preprocessing and absolute-first/base-fallback behavior. Other Browser/GFX
URL helpers, string transport, HTTP/HTTPS/file loading, redirects, and navigation
remain documented migration points using the same qualified backend.
The AH scheme matrix describes future addressing capability separately from
current transport. AH4 owns document URL/frozen-base lifetime. [AH5](../platform/ah5-origin-representation-and-same-origin.md)
adds addressing-owned tuple/opaque origins and Browser-retained document origins.
Complete ordinary http/https/file document state is prepared before response
acceptance; unsupported creation contexts fail through the existing lifecycle.
File origins are fresh opaque values per new load, retained for same-document
operations; this defines no filesystem permissions or security enforcement.
Origins, URL equality, and history associations remain distinct.
[AH6](../platform/ah6-resource-addresses-and-identity-keys.md) adds addressing-owned
resource purpose, operation capability and fragmentless retrieval identity. Browser
retains complete stylesheet references separately from dispatch-time request records;
CSS event admission requires exact issued provenance and immutable response metadata.
Checked command delivery settles failures locally. CSS buffering retirement is
separate from generation-wide network cancellation. Image keys and bus schemas are
unchanged. Wider AH work remains pending in the [feature-gap tracker](../engine-feature-gap-tracker.md).

[AH7](../platform/ah7-html-resource-reference-discovery.md) adds an on-demand
Browser inventory of supported authored HTML references, using committed DOM
and AH4 document/base state. Entries retain source occurrences, complete AH6
addresses and ordered diagnostics. `Tab::document_address_debug_snapshot()`
reaches the existing page diagnostic and appended redacted resource inventory.
Script is a purpose classification only. No loader, retained resource association,
render invalidation, AG schema or execution behavior changes.

## AI1: Fetch and networking ownership contract

The [AI1 Fetch, HTTP networking, and response-handling contract](../platform/ai1-fetch-http-networking-response-contract.md)
defines the intended handoff from AH addresses through Fetch coordination and
individual backend attempts to document/resource consumers. Fetch owns request
construction and metadata, redirects, response metadata and incremental bodies,
typed failure semantics, diagnostics and deterministic internal debug output.
Addressing retains URL/origin semantics. Browser retains issuance context,
document/base/origin lifetime, response admission, attachment identity and
invalidation; CSS, Layout and Paint keep their established responsibilities.

At AI1's documentation-only checkpoint, `FetchStream`/`net::fetch_stream` inputs
were strings; existing HTTP/HTTPS/file loading and Rust runtime events formed
the implementation baseline. AI2's implemented handoff is described below. The target preserves streamed HTML, immutable
response provenance, AH6 stylesheet correlation and AH8 final-response bases.
HTTP error statuses remain conceptually distinct from body/network failures and
consumer rejection; current image-status handling requires later migration.
Ordinary admitted headers survive redirects where applicable, while target-derived
fields are regenerated and authorization cannot leak across origins. AH still
represents URL userinfo; initial AI Fetch admission rejects unsupported credentials
before backend execution. These restrictions are initial capability limitations.

Executable models/backends/redirects remain AI2–AI9. Future AT cache capability
composes with Fetch coordination; no cache, cookie, CORS or authentication framework
is introduced. JavaScript networking/event-loop integration is excluded; existing
Rust workers, asynchronous commands/events and platform routing remain necessary.
Contract authorship does not establish merge, implemented AI behavior or milestone
completion; the [feature-gap tracker](../engine-feature-gap-tracker.md) retains
those distinctions.

## AI2: Typed request construction and production handoff

[AI2](../platform/ai2-typed-fetch-request-construction.md) implements Fetch-owned,
I/O-free request admission using AH addresses and actual optional source context.
Document, stylesheet and image producers hand owned requests through the bus and
network runtime into the existing worker. Checked purpose/route/slot compatibility
prevents unsupported or mismatched execution; raw request strings are no longer a
parallel public dispatch API. Shared ordered HTTP fields preserve bytes/repetition,
while executable request fields are restricted to the pinned adapter's capabilities.

Cross-document navigation prepares and enqueues before committing history,
generation or page reset; rejected preparation/send preserves available document
state and outstanding work. Same-document identity and exact normalized issuance
remain distinct contracts. Address-bar hostname:decimal-port input retains its
explicit HTTPS authority interpretation; hyperlink parsing remains AH-owned.

Local-file execution uses Addressing's pinned native path conversion, preserving
normalized issued metadata while decoding filename bytes once and excluding
query/fragment. Conversion never supplies a literal serialized-path fallback.

Request/errors/CoreCommand Debug redact private contents. Legacy response events,
native file platform qualification, backend redirects/authentication and failure
diagnostics remain qualified migration boundaries. In particular initial URL credential rejection
**does not prevent credentials introduced by backend-followed redirects**; AI5/AI6
own full hop admission. The implementation contract and gap tracker distinguish
request completion from future response/backend/security work and qualification.

---

## AI4: Shared Fetch lifecycle and deterministic acquisition

[AI4](../platform/ai4-network-backend-and-deterministic-fake-network.md) adds a
private `HttpResponseBackend` for selected-response acquisition. The real adapter
and immutable fake supply existing response facts and an owned fallible reader
into one production HTTP lifecycle. Fetch retains metadata validation, null-body
handling, streaming, byte limits, cancellation checkpoints and terminal events.
The fake performs no network/file/native-TLS I/O and has no real fallback.
Direct local-file dispatch stays separate. Agent initialization occurs only in
real HTTP acquisition after pre-cancellation, rather than for file/fake requests.

This seam does not expose real redirect hops: ureq still follows internally,
including its documented credential-bearing redirect limitation. AI5/AI6 retain
controlled attempts and hop admission. No runtime/bus injection or policy is added.

## AJ1: Static document loading and page assembly contract

[AJ1](../platform/aj1-static-document-loading-and-page-assembly-contract.md)
defines Document Loading as a logical Browser/runtime responsibility using the
existing document, addressing and stylesheet attachment state. AH owns addressing
semantics, AI owns Fetch facts/execution, AE owns HTML construction, CSS owns
parsing/cascade/computation, and AC owns retained rendering orchestration.
Final static input settlement concerns the current committed document and its
selected supported stylesheet dependencies; streaming, resource work and preview
rendering can overlap. Failed dependencies can settle without contributing CSS,
while unsupported imports, inert scripts and unrelated resources create no
implicit assembly wait. Existing CSS-backed render preparation consumes these
inputs without a new loader or eager style stage. AJ1 is documentation only;
its source/status and known implementation gaps are explicit in the contract
and [feature-gap tracker](../engine-feature-gap-tracker.md).

The [AJ closeout](../platform/aj10-static-page-assembly-closeout.md) links the
implemented lifecycle and the resource-backed AG observations. AG owns the
finite loopback inputs, authored expectations and verdicts. The frame certificate
and runtime loading semantics remain in Browser and their existing producers.


[AJ2](../platform/aj2-document-load-completion-and-lifecycle-observation.md)
retains accepted document body completion and typed fatal causes within the
existing load. Its tab-private query derives current supported input settlement
from committed parser/document facts and ordered slot/request/runtime state.
Invariant errors remain distinct from pending work and unavailable evidence.
Mechanical input settlement does not certify response eligibility or assembly;
accepted rendering still requires AC's actual frame/artifact checks. Bounded
redacted Debug observes the existing owners without a public loader API.

## AK1 image and media resource loading contract

[AK1](../platform/ak1-image-media-resource-loading-contract.md) assigns image
dependencies, supported candidate selection, fetch and decode coordination,
and artifact metadata to Image/Media Resource Loading within the existing
Browser/runtime lifecycle. AJ coordinates resource work with the committed
document and retained rendering. Layout uses current intrinsic metadata to
produce used geometry and presentation. Paint consumes that presentation and
eligible image artifacts. The contract records the production subset and the
implementation and qualification boundaries for the later AK issues.

# 📤 Message Bus (CoreCommand / CoreEvent)

At the heart of the engine is a **message-driven architecture**.

Every tab has a unique `tab_id`, and commands/events must carry it:

```

Tab → (CoreCommand) → runtime_net / runtime_parse / runtime_css
runtime → (CoreEvent) → Tab

```

Each runtime operates independently:

- The **network runtime** streams raw bytes.
- The **HTML parser** builds DOM fragments incrementally.
- The **CSS stylesheet runtime** buffers stylesheet bytes, assembles UTF-8 text, handles aborts, and emits decoded stylesheet blocks.
- Events are routed back to the main thread through winit’s event loop (`UserEvent::Core`).

This design guarantees:

- thread safety  
- predictable lifetimes  
- true tab isolation  
- no shared mutable state between threads  

The UI remains responsive even during heavy parsing or networking.

---

# 🌳 DOM Tree

HTML is parsed incrementally:

1. The tokenizer receives streamed bytes from the network.
2. The parser builds the tree node-by-node.
3. After incremental work, the parser emits a mode-bearing patch-based
   `DomPatchUpdate` publication.

`DocumentPublication` carries the parser-selected mode, one document handle,
and one `DomVersion` transition with its patch payload. Browser tabs stage and
apply the complete publication atomically through `DomStore`, materialize the
candidate DOM, and resolve mutation identities plus bounded old/final details
directly from the committed and staged arenas before constructing composable
neutral `DomMutationFacts` and committing. CSS classifies the complete fact set
once; Browser independently derives intrinsic rendering consequences. Inert
publications remain DOM commits without synthetic style invalidation.
AF9 preserves the coarse fact set and adds bounded exact committed old/final
attribute and text details. Precision failure widens CSS work but does not
weaken transactional publication or intrinsic mutation truth.

DOM nodes are simple, ergonomic Rust enums:

```rust
enum Node {
    Document { children: Vec<Node> },
    Element { name, attributes, style, children },
    Text { text },
    Comment { text },
}
```

Inline style attributes are stored in the node but do not affect layout until
the CSS cascade applies. Legacy compatibility APIs can still write a
compatibility declaration vector into `Node::style`; Milestones R and S define
the structured cascade and computed-style contracts that replace that
DOM-attached style bridge. Milestone U integrates those contracts into the
runtime path and isolates remaining browser-facing dependencies on
`Node::style`.

### Node IDs

Each `Node` has an `Id`. `Id(0)` means "unset". IDs are assigned during DOM construction by the
HTML builder and are deterministic for a given DOM snapshot (depth-first pre-order traversal with
children visited in source order). IDs are not guaranteed stable across different DOM builds or
parse runs if the tree shape changes.

---

# 🎨 CSS Engine

CSS is processed in four phases:

### 1. **Syntax Parsing**

`runtime_css` currently assembles decoded stylesheet text and emits it back to
the browser/page integration path. CSS parsing semantics remain owned by
`crates/css`; browser/page state owns stylesheet attachment order and lifetime.
A future parse-worker model may use another runtime thread as an execution host
for `crates/css`, but it must not move CSS semantic ownership into
`runtime_css`.

The syntax contract for Milestone N lives in:

* `docs/css/syntax-parser-contract.md`

The engine-facing CSS rule/value model contract for Milestone O lives in:

* `docs/css/o1-rule-value-model-architecture.md`

The cascade architecture contract for Milestone R lives in:

* `docs/css/r1-cascade-architecture-style-resolution-contract.md`

The stable cascade/style-resolution debug-output contract for Milestone R lives
in:

* `docs/css/r8-cascade-style-resolution-debug-output.md`

The AF5 pass-scoped stylesheet collection, source identity/order, and
pre-winner diagnostic contract lives in:

* `docs/css/af5-stylesheet-rule-collection-source-order-contract.md`

The AF6 CSS Cascade Level 5 supported priority, validated input, reusable
winner workspace, sparse winner, error, and bounded candidate/winner
diagnostic contract lives in:

* `docs/css/af6-cascade-ordering-winner-selection-contract.md`

The AF7 total specified-value/defaulting source-resolution and symbolic
inheritance contract lives in:

* `docs/css/af7-specified-value-defaulting-source-resolution.md`

The lower cascade contract owns semantic identity/order and matched-input
types; private collection integration owns flat storage and exposes only the
opaque collection plus bounded diagnostic projection.

The Milestone R close-out and computed-style handoff contract lives in:

* `docs/css/r9-cascade-invariants-supported-property-behavior-computed-style-handoff.md`

The Milestone S property system and computed-style runtime handoff contract
lives in:

* `docs/css/s9-property-system-computed-style-runtime-contract.md`

The Milestone T CSS hardening threat model and invariant contract lives in:

* `docs/css/t1-css-hardening-strategy-threat-model.md`

The implemented CSS hardening limits, fuzzing workflow, regression corpus, and
CI repro workflow live in:

* `docs/security/css-hardening.md`

The Milestone U runtime integration architecture and CSS pipeline ownership
contract lives in:

* `docs/css/u1-runtime-integration-architecture-css-pipeline-ownership.md`

The Milestone U close-out runtime integration contract and future extension
points live in:

* `docs/css/u8-runtime-integration-contracts-extension-points.md`

The syntax layer owns:

* tokenizer and parser entry points
* structured stylesheet parsing on top of tokens
* syntax-layer AST output plus explicit compatibility projection
* deterministic malformed-input recovery
* parser diagnostics and limit enforcement
* stable debug/snapshot output for regression tests

The shipped browser path now treats the engine-facing model parse result as the
default stylesheet product. Stylesheet text is parsed through the structured
syntax-layer entrypoints, converted into the Milestone O rule/value model, and
stored that way in page state. Compatibility projection still exists, but only
for legacy callers that have not moved to the structured model, cascade, and
computed-style contracts.

### 2. **Engine Rule/Value Model**

Milestone O defines the distinct engine-owned stylesheet/rule/declaration/value
layer between syntax parsing and cascade.

That layer:

* is built from structured `css::syntax` output
* owns long-lived stylesheet/rule/declaration/value storage
* replaces raw declaration-string handling as the permanent engine direction
* preserves canonical names plus source/debug metadata where needed
* remains separate from selector matching and cascade winner resolution

Compatibility adapters still exist for legacy callers, but they are not the
intended permanent handoff into cascade.

### 2.5. **Selector DOM Projection**

Milestone AF4b defines CSS's storage-independent query boundary over the
parser-created DOM. `SelectorDomIndex` is constructed explicitly and fallibly:
authoritative cascade/computed/runtime paths accept `Node::Document`; the
unbounded element-subtree constructor is a test-only seam, while legacy
`attach_styles` uses the crate-private bounded subtree path for its declared
element-root compatibility. Both subtree paths have explicit closed-subtree
provenance. There is no generic `from_root`.

The projection records actual document-element identity, canonical element
namespace/local name, parent and previous/next element siblings, ordinary
direct element children, exact ordinary direct text nodes, and ordered neutral
attribute facts. Non-element nodes do not corrupt element sibling axes.
Template-associated fragment contents remain outside the host's ordinary child
axis through HTML's typed association.

CSS owns attribute-name/value comparison, ID/class semantics, selector
matching, and typed tree-structural pseudo-class meaning. Source DOM identity is only mapped to
the distinct CSS-local `SelectorDomElementId`; patch and retained-render IDs are
not reused. Nested documents, ambiguous direct document elements, canonical-
name violations, selector-ID exhaustion, and reported capacity/reservation
failures are typed projection errors. See
`docs/css/af4b-selector-dom-query-contract.md`.

AF4d adds `:root`, `:empty`, `:first-child`, `:last-child`, and `:only-child`
through that boundary. Text mutations are neutral Browser facts classified by
CSS; only `Some(StyleInvalidationPlan)` advances the retained style-input
generation. The direct text-to-Layout path remains independent.

AF9 adds an owned immutable CSS dependency artifact extracted from AF5 active
rules with supported declaration candidates. It freezes type, ID, class,
attribute/predicate, structural, and relationship dependencies into sorted
keyed groups used through binary search, while preserving composed
dependency-to-subject paths. Mutation lookup probes those groups with borrowed
ID/class/attribute candidates; unchanged class values avoid tokenization and
Quirks folding does not allocate candidate strings. Browser can only
retain it under document identity plus the existing stylesheet generation,
ask CSS to validate the matching environment, and pass neutral facts back for
an opaque no-op/suffix/full decision. Structural changes remain full Style
execution. See
`docs/css/af9-selector-cascade-invalidation-dependencies.md`.

### 3. **Cascade**

The structured cascade path produces `ResolvedDocumentStyle` without mutating
DOM-attached declaration vectors. `attach_styles(dom, sheets)` remains a
compatibility projection for older callers, but it is not the browser view
handoff.

Milestone R's structured cascade path:

* consumes selector match outcomes rather than reparsing selector text
* resolves winners with explicit precedence keys
* models author stylesheet declarations, author inline declarations, and
  declaration-level `!important` ordering in the current scope
* owns the initial/default value table plus inheritance/default fill for the
  supported property subset
* produces deterministic style-resolution outputs independent of DOM mutation
* exposes stable cascade and resolved-style snapshots for regression triage

AF6 refines the winner portion of that historical path. Inline declarations
are typed element-attached author declarations rather than synthetic
high-specificity rules. Production performs one admission/count pass and one
borrowed-candidate evaluation pass, using a reusable property-registry-sized
workspace with no candidate-wide hash table. Winner and budget failures remain
CSS-owned and propagate through computed style and Browser orchestration.
`cascade_evaluation_diagnostic(...)` is the bounded production-triage surface;
it retains one authoritative bounded serialization and accounts all
diagnostic-owned live heap capacity, including indexed finalization scratch.
Its candidate and winner record vectors follow CSS-owned minimum-eight checked
geometric growth, bounded by record and live-byte limits and verified again
against actual allocator capacity. Exact-sized diagnostic text, remap, marking,
and serialized storage remain exact-reserved.
The production resolution budget is crate-private. R8 strings remain internal
regression fixtures and consume validated inputs without independently
revalidating or resolving winners.

The current structured DOM-level cascade output is `ResolvedDocumentStyle`.
`attach_styles(dom, sheets)` remains only as a compatibility projection from
that output into `Node::style` for legacy consumers. It deliberately retains
unit-return degradation and clears stale legacy vectors on failure, including
selector-DOM construction failure. It may use the explicit element-subtree
path for its historically accepted element root; authoritative document APIs
propagate typed errors instead.
The bounded production-triage surface is
`cascade_evaluation_diagnostic(...)`. Internal exact-string fixtures include
`cascade_evaluation_debug_snapshot(...)`, `ResolvedStyle::to_debug_snapshot()`,
`ResolvedDocumentStyle::to_debug_snapshot()`, and
`resolve_document_styles_debug_snapshot(...)`, which returns a typed error when
its document selector projection cannot be built rather than returning a
successful error string.
The current document-level integration remains function-oriented. Any future
style-resolution session object or first-class inline declaration-list
entrypoint must preserve the structured cascade boundary.

### 4. **Computed Styles**

Milestone S defines the property-aware computed-style pipeline:

```
DOM + StylesheetParse[]
  -> ResolvedDocumentStyle
  -> ComputedDocumentStyle
  -> StyledNode tree
```

`ComputedStyle` is the final runtime CSS contract for the supported property
subset. It stores typed, normalized values; exposes private-field accessors and
deterministic property iteration; and is assembled through
`ComputedStyleBuilder` rather than ad hoc field mutation.

The shipped browser view path calls `PageState::build_style_phase_output()`.
Page state reuses or recomputes owned `ResolvedDocumentStyle` and
`ComputedDocumentStyle` artifacts, then calls
`build_style_tree_from_computed_styles(...)` to rebuild a borrow-backed
`StyledNode` view wrapped in `StylePhaseOutput` without writing to
`Node::Element::style`.

Downstream systems consume `ComputedStyle` or `StyledNode`. They do not parse
CSS text, inspect cascade winners, duplicate property metadata, or recover from
invalid supported declarations after computed-style assembly.

Milestone AF1 further formalizes the selector/cascade/computed-style boundary
and the retained-style invalidation handoff in
`docs/css/af1-selector-cascade-computed-style-architecture-contract.md`.
Browser/runtime supplies DOM and stylesheet change facts and retains the
opaque CSS-owned invalidation plan; CSS owns selector-semantic safety,
canonicalization, merging, and plan-aware style execution. The runtime records
actual reuse, incremental execution, or full fallback without defining a
second selector-aware invalidation enum.

AF9 keeps AD7 downstream of that execution: CSS first classifies selector and
cascade dependencies, recomputes required style, and compares computed styles;
only then may Browser consume CSS's property-impact projection to narrow
Layout/Paint scheduling.

---

# 🖌️ Style Tree

From the DOM, we build a parallel **style tree**, where each node is a pair:

```
( DOM node, ComputedStyle, styled children[] )
```

This tree is what the layout engine consumes.

The normative rendering ownership and phase-boundary contract lives in:

* `docs/rendering/v1-rendering-architecture-ownership-phase-contracts.md`
* `docs/rendering/v2-rendering-pipeline-phase-output-models.md`
* `docs/rendering/v3-retained-state-versus-rebuilt-state-ownership.md`
* `docs/rendering/v4-invalidation-and-rebuild-entry-points.md`
* `docs/rendering/v5-explicit-runtime-render-orchestration-path.md`
* `docs/rendering/v6-deterministic-debug-surfaces-and-phase-regression-coverage.md`
* `docs/rendering/v7-rendering-pipeline-invariants-and-extension-hooks.md`
* `docs/rendering/ac1-retained-render-state-runtime-contract.md`
* `docs/rendering/ac4-deterministic-render-work-plans.md`
* `docs/rendering/w1-box-tree-layout-model-contract.md`
* `docs/rendering/w2-structured-box-tree-data-structures.md`
* `docs/rendering/w3-display-to-box-generation-behavior.md`
* `docs/rendering/w4-anonymous-box-generation-supported-subset.md`
* `docs/rendering/w5-containing-block-relationships.md`
* `docs/rendering/w6-block-formatting-context-foundations.md`
* `docs/rendering/w7-inline-formatting-context-foundations.md`
* `docs/rendering/w8-box-generation-formatting-debug-surfaces.md`
* `docs/rendering/w9-box-tree-invariants-extension-hooks.md`
* `docs/rendering/x1-sizing-architecture-flow-correctness-contract.md`
* `docs/rendering/x2-structured-size-resolution-model-inputs.md`
* `docs/rendering/x3-width-height-resolution-supported-subset.md`
* `docs/rendering/x4-intrinsic-sizing-supported-content.md`
* `docs/rendering/x5-min-max-sizing-constraints.md`
* `docs/rendering/x6-percentage-sizing-targeted-subset.md`

---

# 📐 Layout Engine

Borrowser has a hybrid layout engine:

* **Block layout** for structural elements (`div`, `p`, `html`, `body`, etc.)
* **Inline layout** for text and inline elements (`span`, `a`, `em`, …)

Layout generates a **BoxTree** from styled content, then projects it into the
current **LayoutBox** geometry structure consumed by paint and hit testing.
Milestones W1 through W9 define this as a distinct layout-owned model derived
from DOM and computed style, with explicit boundaries for display-to-box
generation, anonymous boxes, containing-block modeling, block formatting
contexts, inline formatting contexts, deterministic debug surfaces, and later
layout extension hooks.

---

## 1. Block Layout (vertical flow)

Block layout processes nodes top-to-bottom:

```
y cursor moves down
width inherited from parent
margins applied from box model
children placed inside padding box
```

Each `LayoutBox` contains:

```rust
struct LayoutBox<'style_tree, 'dom> {
    box_id: BoxId,
    kind: BoxKind,
    style: &'style_tree ComputedStyle,
    source: BoxSource<'style_tree, 'dom>,
    node: &'style_tree StyledNode<'dom>,
    rect: Rectangle,
    children: Vec<LayoutBox<'style_tree, 'dom>>,
    containing_block: Option<ContainingBlockId>,
    formatting_context: Option<FormattingContextId>,
}
```

Block layout computes:

* final width
* final height
* position of children
* handling margins & padding

The block model is now fully integrated with BoxMetrics.

---

## 2. Inline Layout (text + inline elements)

Inline layout is more sophisticated and replicates core browser behavior:

### ✔ Whitespace collapsing

`"a   b"` becomes `"a b"`

### ✔ Tokenization into:

* **Words**
* **Collapsible spaces**

### ✔ Fragmentation into **line boxes**:

Each line contains:

* a list of `LineFragment`
* actual positioned rects for each word/space
* style applied per fragment

### ✔ Inline Run Collection

Borrowser walks the subtree and collects inline content, stopping at block boundaries.

### ✔ TextMeasurer abstraction

Inline layout depends on a `TextMeasurer` trait:

```rust
trait TextMeasurer {
    fn measure(&self, text: &str, style: &ComputedStyle) -> f32;
    fn line_height(&self, style: &ComputedStyle) -> f32;
}
```

This keeps layout independent of any rendering backend (e.g., egui).

---

## 3. Inline + Block Integration

After inline layout produces line boxes:

* Their height determines the block’s content height.
* Padding is applied around them.
* Block children appear below inline content.
* Margins adjust spacing between sibling blocks.

This creates a clean unified flow layout.

---

# 🖼️ Painting

Rendering is done via `egui` + `wgpu`, but **painting logic is custom**:

### For each LayoutBox:

1. Paint background color
2. Paint its inline content (LineBoxes → LineFragments)
3. Recursively paint children

Painting uses only the geometry computed during layout.

`egui` is used for the **UI shell** (tab strip, URL bar, etc.) and as a **drawing API** for page painting.
It is not used as the page layout engine — layout comes from the `layout` crate.

---

# 🔄 Frame Pipeline

Each page-rendering frame now follows this explicit orchestration contract:

```
1. Receive `CoreEvent`s and update page-owned DOM/style/resource/input invalidation state.
2. Runtime invalidation enters as `RenderInvalidationRequest`.
3. `Tab::request_render_work(...)` queues work in `PendingRenderWork`.
4. `browser::view::content(...)` starts the next orchestrated frame attempt.
5. `browser::rendering::prepare_page_frame(...)` asks `PageState` to derive a deterministic `RenderWorkPlan` from retained dirty state and pending invalidation work.
6. `browser::rendering::prepare_page_frame(...)` asks `PageState` for `StylePhaseOutput`.
7. `browser::rendering::execute_prepared_page_frame(...)` executes the viewport frame.
8. `gfx::viewport::execute_viewport_frame(...)` prepares the current layout and paint execution inputs.
9. `layout::layout_document(LayoutPhaseInput::from_style_output(...))` produces `LayoutPhaseOutput`.
10. `gfx::paint::paint_page(PaintPhaseInput::new(...), PaintArgs { ... })` emits immediate paint commands for the current frame.
11. `RenderFrameExecutionTrace` records the orchestration decision for the frame attempt.
```

`PageState::derive_render_work_plan(...)` is the browser/runtime planning
boundary for the current frame attempt. It normalizes retained dirty state and
pending invalidation work into a deterministic `RenderWorkPlan` before style,
layout, or paint execution starts. The planner coordinates runtime work from
typed dirty state and retained style artifact status; it does not perform CSS,
layout, or paint semantics.

`PageState::build_style_phase_output()` remains the page-owned style
preparation implementation. It reuses or recomputes retained
resolved/computed-style artifacts, then rebuilds a borrow-backed
`StylePhaseOutput` through `build_style_tree_from_computed_styles(...)`.
Layout and paint remain frame-local rebuilt artifacts until a later retained
layout or retained-paint hook is implemented explicitly.

Milestone U introduced page-owned DOM/style/stylesheet generations and a
`PageStyleCache` so clean frames can reuse computed style. Milestone V makes it
explicit that style artifacts are retained, while `StyledNode`, layout, and
paint outputs remain rebuilt derived state until later rendering milestones add
retained downstream caches. Milestone V6 adds deterministic debug snapshots for
`StylePhaseOutput`, `LayoutPhaseInput`, `LayoutPhaseOutput`,
`PaintPhaseInput`, and `RenderFrameExecutionTrace` so representative pipeline
flows can be asserted without pixel-diff tests. Milestone V7 closes the
milestone by documenting the invariant and extension-hook contract that future
layout, paint, invalidation, and retained-state work must extend deliberately.

---

# 🪢 Concurrency Model

Borrowser strictly isolates responsibilities:

| Thread           | Responsibility                |
| ---------------- | ----------------------------- |
| **Main thread**  | UI, layout, rendering         |
| `runtime_net`    | HTTP streaming                |
| `runtime_parse`  | DOM building                  |
| `runtime_css`    | CSS stylesheet byte buffering, UTF-8 assembly, abort handling, and decoded-block event emission |
| winit event loop | Dispatches CoreEvents to tabs |

All communication is message-driven, no shared state.

---

# 📦 Page State

Each tab maintains:

```rust
struct PageState {
    dom: Option<Node>,
    head: HeadMetadata,
    visible_text_cache: String,
    rendering: RetainedRenderState,

    // later derived caches:
    layout_cache: Option<PageLayoutCache>,
}

struct RetainedRenderState {
    document_styles: DocumentStyleSet, // document/source-ordered stylesheet slots
    generations: PageStyleGenerations,
    style_cache: Option<PageStyleCache>, // owned ResolvedDocumentStyle + ComputedDocumentStyle
    style_dirty: bool,
    layout_dirty: bool,
    pending_style_invalidation: Option<css::StyleInvalidationPlan>,
}
```

Compatibility projection still exists during migration, but it now happens
from structured `ResolvedDocumentStyle` output inside the cascade boundary
rather than as the core style-resolution result.

The remaining `Node::style` declaration vector is likewise a migration-only
cascade bridge and is not the intended long-term style-resolution contract.
`PageState` is still the document lifecycle owner, but retained rendering state
is now grouped under an explicit `RetainedRenderState` sub-owner. That struct
is the storage boundary for document stylesheet order, style generations,
persistent owned style artifacts, and change-scoped recomputation.
`DocumentStyleSet` exposes loaded stylesheet artifacts in document/source
order; pending, failed, and aborted slots preserve cascade position without
contributing declarations.

Derived style/layout caches must respect Rust ownership boundaries. If
`StyledNode` or `LayoutBox` remain borrow-backed views over the DOM, they must
not be stored self-referentially inside `PageState`. Long-lived caches should
either store owned style artifacts keyed by stable node identity, use an arena
owned outside the borrowed view, or rebuild borrow-backed trees from owned DOM
and computed-style artifacts when needed.

---

# 🔮 Future Directions

See the full [ROADMAP.md](ROADMAP.md) for upcoming work:

* Inline-block & display model
* Borders, backgrounds, floats
* Page-level caching: no rebuild on every frame
* Debug overlay (paint lines, box outlines)
* More CSS properties (width, height, overflow, font, etc.)
* JavaScript runtime integration

---

# ⌨️ Input Subsystem Boundaries

The input subsystem is split across crates with explicit responsibilities:

- input_core: state + editing semantics, UI-agnostic, deterministic, heavily tested
- gfx::input: routing + focus policy + hit-test integration + caret positioning
- browser: owns lifecycle + navigation reset semantics + persistence rules

Allowed dependencies for input-related modules:

| crate | allowed dependencies |
| --- | --- |
| input_core | std (+ html if chosen) |
| gfx | layout, egui, input_core |
| browser | gfx, input_core |

Reviewer note: these boundaries are enforceable without cross-checking other
subsystems; keep input logic within the crates listed above and avoid adding
new dependencies that bypass this table.

---

# 🎯 Design Philosophy

Borrowser is built with four principles:

AF4a publication refinement: parser-selected document metadata travels
atomically with the runtime DOM publication envelope. Browser owns publication
identity/version and lifecycle state, while CSS owns the immutable selector
matching environment and all selector semantics.

### **1. Clarity over cleverness**

Every subsystem should be readable and teachable.

### **2. Clean modular boundaries**

Each crate handles one job, no cross-contamination.

### **3. Real browser behavior**

Correctness first, shortcuts avoided unless explicitly temporary.

### **4. Extensible foundations**

Everything is designed so future features (layout modes, floats, transforms, JS) can plug in naturally.

---

## AG1: parser terminal outcomes and focused conformance tooling

`CoreEvent::HtmlParseFinished` carries a typed
`Result<HtmlParseCompletion, HtmlParseFailure>`. Successful completion identifies
the last sent publication by DOM handle, version, and parser-selected document
mode. It follows finalization and all preceding publications on the same event
channel; it is not a Browser commit acknowledgement or render-ready signal.
Initialization, execution, finalization, handle exhaustion, mode/preselection,
and unfinished-input closure failures remain parser/runtime-owned. They are not
`DocumentPublicationFailure` variants.

Each accepted parser session terminates once unless explicitly cancelled or
superseded. Fatal errors discard unpublished patches without rolling back prior
publications. Existing decode-error draining policy is preserved. A failed patch
send cannot produce successful completion. Receiver loss makes terminal delivery
impossible; consumers must treat transport loss as failure, never success.
`CancelRequest` reaches both networking and parsing. Navigation/tab closure,
document network failure, and Browser commit failure stop the matching work;
stale tab/request generations remain filtered by Browser.

`Tab::on_core_event` now returns Browser publication/validation failures while
retaining their visible status. Parser failures stay in the terminal event.
Browser accepts success only when the terminal handle/version/mode agrees with
its committed document. Document failure stays latched until navigation resets
it. Intermediate publications say `Parsing document`; network completion says
`Document response complete`; only accepted terminal success permits
`Document parsed`. User-visible loading combines parser state and pending
stylesheets; stylesheet completion cannot erase a document failure.

Networking emits at most one HTML `NetworkStart` for a request: HTTP redirects
resolve before that event, which carries the final response URL; file loads emit
it after opening the file. A response streams chunks and then either completes
or fails; an early transport/open/cancellation error can occur without a start.
The network runtime forwards these events without synthesizing response restarts.
Browser accepts the first start only while parsing is pending and no response
has been accepted. Repeated starts are ignored, including during streaming,
without clearing committed publications or restarting parsing. After parser
completion or document failure, HTML network events cannot alter document state.
Only a new cross-document navigation or refresh resets this lifecycle and request
generation; fragment navigation does not. Parser/publication protocol violations
still report errors, and no same-request event can replace an earlier document
failure with success or pending state.

`crates/conformance` is separate tooling. It supplies fixed document response
bytes at the normal resource boundary and uses Tab navigation, parser runtime,
Browser publication and authored stylesheet reconciliation. AG1 originally
observed only a guarded opaque canvas-color sample from `Tab::ui_content`'s
production egui output. AG5–AG8 extend selected observations and tooling without
reimplementing parser, CSS, Layout or Paint semantics.

The current `Tab::render_observed_frame` boundary calls the same production
rendering body and returns a read-only `CompletedPageFrame` only after parser
completion, Browser commit, accepted rendering and retained-artifact validity
checks. Tooling projects committed DOM structure, selected actual computed-style
values and direct DOM-backed retained border boxes while that frame borrow is
valid. Canvas-only execution retains the normal `ui_content` path. CSS owns
computed values, Layout owns geometry, GFX Paint owns paint output and Browser
owns orchestration, retained state and observation validity. Internal node and
box identities do not become cross-engine identities or public snapshot APIs.

The guarded paint observation still proves only one opaque canvas-background
sample, not general painting, text or GPU rasterization. Scoped direct reference
relationships currently compare a present target's computed background color;
they do not establish full visual reftest success. Native Chromium inspection and
Borrowser capture provenance remain distinct from common exact comparison
projections. All selected Chromium capture and cleanup finish before Borrowser
parser workers start. Independent expectations, cross-engine differences,
relationship verdicts, unsupported coverage and execution errors remain separate.

See [AG5 observation authority and domains](../conformance/ag5-phase-comparison-projections.md),
[AG6 discovery](../conformance/ag6-fixture-discovery-and-metadata.md),
[AG7 references](../conformance/ag7-focused-external-tests-and-references.md) and
[AG8 reporting and suites](../conformance/ag8-deterministic-reporting-and-suites.md).
The [conformance guide](../../crates/conformance/README.md) documents the supported
workflow and evidence limits. This is focused static HTML/CSS infrastructure,
not broad WPT or browser compatibility.

## AH8 authored CSS resource observation

The [AH8 candidate contract](../platform/ah8-css-resource-reference-discovery.md)
adds CSS-owned authored discovery, Browser attachment-owned admitted response
bases and addressing-owned resolution/independence. The existing Tab diagnostic
exposes it on demand without commands, effective dependencies or retained inventory.
The parser dependency is integrated at its qualified immutable revision; final
required Borrowser validation remains pending.

## AH9 local addressing conformance observation

[AH9](../platform/ah9-addressing-conformance-fixtures-and-snapshots.md) adds a closed
local input alternative to the existing conformance catalogue. Addressing owns
all URL/origin/key semantics; Browser owns committed document/base lifetime and
HTML discovery; CSS owns source parsing/decoding and authored CSS discovery.
The harness selects and serializes these production values, without recomputing
engine rules. Existing AG5 observations retain accepted-frame authority.

The existing `conformance-observation` feature exposes a borrowed, read-only
addressing observation and command-state correlation. It has no ordinary UI
consumer, retained inventory or raw Debug mode. Synthetic exact snapshots stay in
tooling. HTML/CSS source labels are observation-local and do not expose runtime
identities; opaque comparison uses actual origin values. A bounded offline driver
accounts for issued commands in both directions and supplies declared CSS through
the existing admission and runtime protocol. The phase path still denies resources.
No network runtime, general loader, capture schema or renderer change follows.

## AI6: Fetch-owned redirect attempts (2026-11-20)

[AI6](../platform/ai6-redirect-handling-limits-final-url.md) replaces AI5's
temporary redirect rejection with bounded individual attempts under Fetch.
The backend executes the admitted current target with following disabled;
original operation/attachment correlation survives all hops. Only the selected
response enters consumer body delivery. Immutable history records entered backend
acquisitions, not server receipt. Addressing still owns URL semantics; runtime
and Browser consumers gain no redirect policy. Qualification and exclusions are
recorded in the AI6 contract, separately from GitHub issue state.

## AI7: Typed network failure boundaries (2026-11-20)

[AI7](../platform/ai7-network-errors-cancellation-timeouts-resource-failures.md)
refines the existing net error enum without changing event envelopes. Fetch
classifies concrete acquisition and HTTP body causes; runtime/bus preserve the
typed category and correlation. Browser retains failure settlement and fixed
presentation text. Synchronous admission stays separate from admitted-operation
failure and HTTP status. Resource limits distinguish encoded bytes, delivered
bytes, response head and framing/trailer metadata. No generic failure lifecycle,
retry, scheduler, policy framework or downstream acknowledgement is introduced.

### AJ7 stylesheet acquisition

Browser owns bounded prepared attachment reconciliation and terminal acquisition
evidence; the existing live map alone admits network/runtime events. AH owns URL
semantics, AI owns acquisition/transport and CSS owns parsing/cascade. Raw bytes
move into terminal attachment evidence before one fallible CSS runtime handoff
copy. See [the AJ7 contract](../platform/aj7-deterministic-stylesheet-acquisition.md)
for independent acquisition/installation outcomes, reservations, fatal publication
errors, event identity, supported response policy and memory-bound qualifications.
