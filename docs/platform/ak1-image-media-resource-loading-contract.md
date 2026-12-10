# AK1 image and media resource loading architecture

## 1. Scope and production baseline

[AK1 (#1142)](https://github.com/joris97jansen/borrowser/issues/1142) defines the
architecture for [Milestone AK](https://github.com/joris97jansen/borrowser/milestone/97).
The production baseline is commit `31bf719c2ac228650e5d4c0334f02f73b4a0c552`,
tree `0e69e462d4fb73a0b0c3a3337ff659d992665158`. This is a documentation-only
contract. The later AK issues implement and qualify the behavior defined here.

The existing production path handles a limited HTML `<img src>` subset.

1. [Tab document publication](../../crates/browser/src/tab/events.rs#L439)
   commits the parser-created DOM and AH document address state, then dispatches
   stylesheet and image work. The page reconciles
   [`ImageSourceBinding`](../../crates/browser/src/page/image_sources.rs#L8)
   by HTML element identity and exact stored `src`. An unchanged binding can
   survive a base-only change. Removed owners retire from the page's bindings.
2. [Browser image dispatch](../../crates/browser/src/tab/discovery.rs#L228)
   passes a typed Image `ResourceAddress` through the existing AI request and
   runtime route. The per-tab
   [`ResourceManager`](../../crates/browser/src/resources.rs#L87) admits
   the response, buffers delivered content, and starts an asynchronous decode
   after matching completion. Its UI pump installs the result as an egui texture.
3. The [Browser render adapter](../../crates/browser/src/rendering/frame.rs#L104)
   uses the selected binding and `ImageProvider` to implement Layout's
   `ReplacedElementInfoProvider`. Layout creates `ImagePresentation` and uses
   available decoded pixel dimensions as `IntrinsicSize` in its supported
   replaced-element path. Paint draws a ready texture or a placeholder using
   Layout's presentation and geometry. Browser queues render work on relevant
   resource changes.

[AH7](ah7-html-resource-reference-discovery.md) observes authored HTML resource
occurrences. [AH8](ah8-css-resource-reference-discovery.md) observes authored
CSS URL occurrences. Both inventories are diagnostic evidence. The effective
HTML loading binding and the CSS applicability boundary are described below.

## 2. Ownership and AJ coordination

| Owner | Authority and handoff |
| --- | --- |
| HTML | Produces parser-created element identity, namespace, tree order, parent context, and reference attributes. Supplies authored dimension and alternative-text facts. URL resolution and decoding belong to AH and Image/Media Resource Loading. |
| CSS | Owns image-value syntax and semantics, applicability, mapping of supported HTML presentational hints into CSS declarations, cascade precedence and winner selection, computed values, and applicable value/base provenance. An eligible effective dependency comes from those semantics using attachment and document facts supplied by Browser. AH supplies URL parsing and resolution. Image decoding belongs to Image/Media Resource Loading. |
| AH addressing | Owns typed URL parsing and resolution and resource-address semantics. Supplies a complete `ResourceAddress`, explicit retrieval identity, and scheme capability facts. |
| AI Fetch | Owns typed request admission and execution, redirects, immutable response metadata, delivery and completion, and typed transport errors. |
| Image/Media Resource Loading | Owns dependency records, supported candidate selection, coordination of AI Fetch and image decode, the resulting artifact and intrinsic metadata, lifecycle and failure diagnostics, and deterministic image debug evidence. Supplies selected-source and dimension-attribute-source provenance, image availability, and applicable fallback metadata. |
| Browser/runtime and AJ | Own active document publication, static assembly coordination, integration of resource work into the document lifecycle, attachment of current results, and retained render invalidation and scheduling. |
| Layout | Consumes current replaced-element intrinsic dimensions, ratios, fallback inputs, and computed style. Owns used sizing, geometry, and layout-facing presentation. |
| Paint | Consumes final geometry, presentation metadata, and eligible decoded artifacts or paint-ready references. Owns drawing and its paint evidence. |

Image/Media Resource Loading is a logical responsibility within the existing
Browser/runtime lifecycle. [AJ1](aj1-static-document-loading-and-page-assembly-contract.md)
continues to govern document loading and page assembly. Committed DOM and AH
address state provide the HTML inputs. Eligible CSS values, when supported,
provide CSS inputs with their own provenance. Resource work can overlap assembly
and rendering. Current image data enters the existing replaced-element and
retained render paths. [V1](../rendering/v1-rendering-architecture-ownership-phase-contracts.md)
and [AC7](../rendering/ac7-retained-paint-artifact-reuse-repaint-planning.md)
continue to govern rendering ownership and retained-artifact reuse.

Layout and Paint must not acquire image resources, select candidates, resolve
resource URLs, decode bytes, or extract natural sizes from encoded or decoded
payloads. Paint must not compute the used box or reinterpret authored attributes
to recover presentation semantics. Layout owns those geometry and presentation
decisions using the supplied metadata and computed style. These constraints are
the AK1 documentation guard.

## 3. Resource categories, discovery and selection

| Category | Baseline and AK scope |
| --- | --- |
| HTML `img[src]` | Existing production loading subset. AK2 and AK3 own ordered discovery and explicit supported selection and rejection outcomes. |
| Responsive HTML images | AK2 and AK3 own the bounded `srcset`, `sizes`, and `picture/source` subset and identify unsupported inputs. Width-based selection requires supported source-size semantics. Full responsive reevaluation and advanced environment behavior are deferred. |
| CSS URL images | AH8 observes authored occurrences. The effective CSS image-loading subset at this base is empty. Eligible effective dependencies are the future handoff. |
| Static media references | AH7 observes `source[src]` under an immediate HTML audio or video parent. AK9 owns static `video[poster]` discovery, loading and fallback where supported, and classification of `audio`, `video`, `source`, and applicable `track` references. Media source and track loading for playback are deferred. |

Discovery preserves document order, owning element or attachment, source
context, candidate order, descriptors, and applicable authored hints. Preserve
missing and empty values, malformed lists, and unsupported cases as appropriate
to the input and stage. The [HTML document base rules](https://html.spec.whatwg.org/multipage/urls-and-fetching.html#document-base-urls)
use the first `base[href]` in tree order and its frozen result, or the applicable
fallback. AH supplies the committed base and URL resolution. AH7 observation
can reflect a newer base while the existing selected image remains bound to
its original resolution. [URL parsing](https://url.spec.whatwg.org/#concept-url-parser)

For HTML, [source-set construction](https://html.spec.whatwg.org/multipage/images.html#creating-a-source-set-from-attributes)
adds a nonempty `img src` to its own set only when the parsed set contains
neither an explicit density descriptor equal to `1x` nor a width descriptor.
That check precedes normalization. For `picture`,
[source-set update](https://html.spec.whatwg.org/multipage/images.html#updating-the-source-set)
uses the first eligible preceding `source` in tree order, considering its
parsed `srcset`, media match, and declared type support before using the
`img` set. A `source` in a media element has a different context from a
`picture` source. [HTML source element](https://html.spec.whatwg.org/multipage/embedded-content.html#the-source-element)

[Density normalization](https://html.spec.whatwg.org/multipage/images.html#normalizing-the-source-densities)
keeps explicit density, uses `1x` for an omitted descriptor, and divides
a width descriptor by the applicable CSS source size.
[Selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source)
keeps the first candidate at each equal density and sorts by density. It
selects the lowest density at or above the device pixel ratio, or the largest
if none reaches it. HTML permits selecting a higher-density candidate whose
data is already available without a network request. AK3 defines the actual
static inputs and scope of support, including any finite-density restriction
or unavailable media evaluation. Such restrictions describe the supported
subset of HTML processing.

Discovery may resolve references early and retain addressing diagnostics.
Those diagnostics must preserve the applicable source-set, normalization,
and selection semantics. If the algorithm would select a candidate and then
fail to parse its URL, discovery must leave that candidate in selection.
[Initial and attribute-driven image updates](https://html.spec.whatwg.org/multipage/images.html#updating-the-image-data)
treat selected-source parse failure as a broken request. Source ineligibility,
candidate-list parsing, a failed selected address, a failed fetch, and a
failed decode are distinct. Failure after selection supplies no unconditional
fallback to `src` or retry of another candidate.

An eligible current image can remain visible during a pending replacement.
Promotion and failure depend on the update path. For example, the optional
[environment-change algorithm](https://html.spec.whatwg.org/multipage/images.html#img-environment-changes)
can leave the current image in place when the replacement fails. These
rules guide later supported lifecycles. The current `src` binding and
per-tab store do not implement the complete current/pending model.

For CSS, the [supported property set](../../crates/css/src/properties/types.rs#L8)
and [computed model](../../crates/css/src/computed/value.rs#L19) have no
supported URL-valued image property at this base. AH8 observations can
include URLs from declarations that never participate. Loading consumes
only effective dependencies whose applicability and value semantics come
from CSS. Each carries the applicable stylesheet or declaration base
provenance to AH. Preserve the retained admitted response base for external
stylesheets and the applicable document/container provenance for inline
styles. AH8 observes inline URLs using the committed document base at
observation time. That observation does not rebase a retained dependency.
An empty CSS URL denotes an invalid resource. A fragment-only CSS URL
has local-reference semantics and does not become an external fetch.
[AH8](ah8-css-resource-reference-discovery.md) ·
[CSS URL processing](https://drafts.csswg.org/css-values-4/#url-processing) ·
[CSS empty URLs](https://drafts.csswg.org/css-values-4/#url-empty) ·
[CSS fragment URLs](https://drafts.csswg.org/css-values-4/#local-urls)

The [HTML poster algorithm](https://html.spec.whatwg.org/multipage/media.html#attr-video-poster)
resolves the poster in document context and uses an image-destination
request. The poster association belongs to the video element, distinct
from audio/video playback data. The existing AH and AI boundary supports
admitted HTTP(S) and local file retrieval, with file-specific constraints.
`data:` and `blob:` are deferred in AH. Parsed addresses, AH capability,
Fetch route admission, policy authorization, and decoder support are
separate decisions. [AH capabilities](../../crates/addressing/src/resource.rs#L77) ·
[AI request admission](../../crates/net/src/request.rs#L65)

## 4. Identity, provenance and lifetime

Preserve the following chain through the existing page and rendering lifecycle.

```text
Authored occurrence → element or attachment → selected candidate and provenance
→ complete resource address → retrieval key → issued operation and lifetime
→ admitted response → decode operation → retained artifact
→ association with the current document and selection
```

An occurrence identifies an authored position and context. An attachment has
an owning document and lifetime. Selection adds source and base provenance
and, where supported, selected density. AH's `ResourceAddress` retains the
complete URL and resource purpose. Its `ResourceIdentityKey` is a fragmentless
retrieval-address projection. Equal retrieval keys do not establish equal
requests, attachments, decode operations, retained artifacts, or cache
entries. `FetchRequest` carries the issuance context, including a navigation
generation. Redirects update targeting while preserving original issuance.
Preserve the requested and final URLs and redirect history as separate facts.
[AH6](ah6-resource-addresses-and-identity-keys.md) ·
[AI request identity](../../crates/net/src/request.rs#L49) ·
[AI6](ai6-redirect-handling-limits-final-url.md)

Today the image store keys lookup by the complete selected URL, including
any fragment, while AI's transport target uses the retrieval projection.
Tab guards incoming image events by active tab and generation. Navigation
activation retires old `Loading` operations and clears document-local
bindings. Entries in `Decoding`, `Ready`, or `Error` can survive in the
per-tab store. The decode completion carries an `ImageId` and result, and
the UI pump looks up that retained entry. A later selection of the same URL
can reuse an entry. The current pump can queue tab render work when a
retained entry changes. [Transport and event projections](../../crates/net/src/request.rs#L159) ·
[Tab event guards](../../crates/browser/src/tab/events.rs#L199) ·
[Navigation retirement](../../crates/browser/src/tab/state.rs#L410) ·
[Request reuse](../../crates/browser/src/resources.rs#L110) ·
[Decode completion](../../crates/browser/src/resources.rs#L328)

For the AK handoff, an operation may finish against a still-valid retained
resource after the original page or selection retires. Publishing into an
active document and causing active-document invalidation require a valid
current attachment independently entitled to consume that exact result.
Retired, superseded, duplicate, cancelled, or mismatched operations cannot
overwrite newer state or invalidate the active page on behalf of a retired
association. These are future implementation invariants. Retention and
disposal can preserve eligible shared artifacts. General cache policy and
compositor integration remain separate from the current per-tab retention
and egui texture installation.

## 5. Fetch, decode and resource limits

AI supplies immutable `NetworkResponseInfo` with request and response
provenance, redirects, status, and headers. `BodyProgress` carries the
delivered byte count and route. The existing image consumer validates the
first response start for the issued request. Completion must match the
admitted response, Image route, and observed nonempty bytes. A complete
supported valid image body remains eligible on HTTP `404` or `500`.
Unusable provenance, unsupported partial representations such as `206`,
null bodies, unmerged `304`, empty input, and incomplete or mismatched
completion cannot proceed to decode. Typed cancellation removes the matching
entry while its transfer is still loading. Decodes already in progress
can continue. [AI3 image integration](ai3-typed-fetch-response-status-headers-body.md) ·
[`NetworkResponseInfo`](../../crates/net/src/response.rs#L89) ·
[`BodyProgress`](../../crates/net/src/body.rs#L60) ·
[Admission and completion](../../crates/browser/src/resources.rs#L180)

[HTML image processing](https://html.spec.whatwg.org/multipage/images.html#images-processing-model)
requires image type and validity to be determined independently of HTTP
success status. HTML recommends applying the image-context sniffing rules
with Content-Type as supplied type. If those rules are skipped, the supplied
type governs type determination. Authored `source[type]` is a selection-time
capability hint. Response Content-Type, sniffed type, validated encoded
format, and intentional engine format policy are distinct. Decode is inert.
It cannot execute embedded code or authorize a fetch. [MIME Sniffing §8.2](https://mimesniff.spec.whatwg.org/#sniffing-in-an-image-context) ·
[Fetch statuses](https://fetch.spec.whatwg.org/#statuses) ·
[Fetch redirects](https://fetch.spec.whatwg.org/#http-redirect-fetch)

The current Image route and Browser buffering use a 20 MiB limit on
delivered content bytes. HTTP content decoding can already have taken place.
After admitted completion, the current manager starts a thread for the
decode. `image::load_from_memory` guesses the format from bytes, and the
worker materializes RGBA before the UI pump rejects zero pixels or more than
16,777,216 pixels. This check limits texture installation. It establishes
no pre-decode or decoded-allocation bound. Browser's direct Cargo dependency
requests PNG and JPEG. Unified features from other dependencies can enable
additional codecs on specific targets. The current byte decoder has no
explicit engine-level codec allowlist. Incidental availability establishes
no supported format guarantee. [Image byte cap](../../crates/tools/src/common.rs#L1) ·
[Worker and pump](../../crates/browser/src/resources.rs#L287) ·
[Decoder](../../crates/browser/src/resources.rs#L410) ·
[Direct Cargo features](../../Cargo.toml#L53) ·
[Locked dependencies](../../Cargo.lock#L1277) ·
[Target-specific clipboard features](https://docs.rs/crate/arboard/3.6.1/source/Cargo.toml.orig)

AK4 owns acquisition and buffering bounds, including aggregate work,
matching terminal transitions, cancellation and retirement of partial
buffers. AK5 must provide the decoder interface and explicit supported
format policy. The interface must distinguish complete admitted input,
decoded output with artifact metadata, and recoverable decode failure.
AK5 owns checked dimensions and allocation arithmetic, decoded allocation
limits, concurrent and aggregate decode work, bounded completion queues,
and retained artifact limits. AK8 owns consumption and release of the
paint-facing use. Exact limits, scheduling, and Rust interface design
belong to those implementation issues.

Keep addressing failure, unsupported capabilities, cancellation, transport
failure, representation rejection, unsupported format, corrupt data, and
resource-limit outcomes distinguishable. HTTP status remains evidence even
when decode succeeds or fails. Unavailable image data or a local image
failure can settle a dependency while the page continues assembling and
rendering.

## 6. Intrinsic metadata and Layout/Paint handoffs

| Information | Authority and use |
| --- | --- |
| Decoded pixels and pixel dimensions | The decoder supplies artifact facts. They may be shared by valid associations. |
| Selected density, density-corrected natural dimensions, and natural ratio | Image/Media Resource Loading supplies natural metadata appropriate to the selected association. For ordinary raster data, the same decoded 1200 × 800 image selected at `1x` gives 1200 × 800 CSS pixels, while `2x` gives 600 × 400 CSS pixels. Equal URLs or shared artifacts do not imply equal natural dimensions. |
| Authored dimension attributes | HTML supplies the raw attribute facts and element context. Image/Media Resource Loading supplies the applicable selected-source and dimension-attribute-source provenance. |
| CSS presentational hints and computed sizing values | CSS maps supported authored dimension facts to presentational declarations, selects the winning declarations through the cascade, and computes sizing values. |
| Availability and independent fallback metadata | Image/Media Resource Loading supplies availability and applicable fallback inputs. AK6 owns their definition and provenance separately from decoded natural metadata and CSS sizing declarations. |
| Used box geometry and presentation | Layout uses computed style and independent natural and fallback metadata to determine used sizing and replaced-element geometry and to prepare presentation, including applicable alternative text. |
| Paint geometry, object placement, and draw input | Paint consumes the used geometry and presentation with the current eligible artifact or paint-ready reference. AK8 defines supported placement, clipping, and drawing. |

The [HTML image processing model](https://html.spec.whatwg.org/multipage/images.html#images-processing-model)
defines density-corrected natural dimensions. HTML's suggested default
rendering maps applicable width and height attributes from the selected
dimension-attribute source to CSS presentational hints. A selected picture
`source` with either dimension attribute supplies the attribute source
for both hints. Keep that source provenance distinct from the current
image's natural metadata. CSS-owned style integration maps supported
hints into declarations for `width`, `height`, and, where applicable,
`aspect-ratio`. They enter the cascade at HTML's author-level,
zero-specificity presentational-hint precedence. CSS determines the
winning declarations and their computed values. A winning author
declaration can override a hint, including with `width: auto`. Layout
must not reconstruct or reapply a losing sizing hint after the cascade,
including indirectly through fallback metadata. Other HTML rendering
semantics can still depend on authored attributes.
[HTML presentational hints](https://html.spec.whatwg.org/multipage/rendering.html#the-css-user-agent-style-sheet-and-presentational-hints) ·
[HTML dimension hints](https://html.spec.whatwg.org/multipage/rendering.html#attributes-for-embedded-content-and-images) ·
[CSS Cascade §6.5](https://www.w3.org/TR/css-cascade-5/#preshint)

A valid nonpercentage dimension pair can supply an `auto w / h` hint.
When the winning computed `aspect-ratio` is `auto <ratio>`, the
replaced-element sizing rule uses an available natural ratio. A
different winning computed value follows its own sizing rule.
[CSS Sizing §4.1](https://drafts.csswg.org/css-sizing-4/#propdef-aspect-ratio) ·
[CSS Images §4](https://www.w3.org/TR/css-images-3/#sizing)

A failed candidate supplies no successful artifact, decoded pixels, or
natural dimensions. An independently valid current image remains eligible
according to the applicable replacement lifecycle. An unavailable image
can still have computed CSS sizing values, independent fallback metadata,
and alternative-text representation. Fallback metadata must not fabricate
decoded natural dimensions or restore a losing CSS sizing hint. Preserve
the distinction between absent, empty, and
nonempty `alt` where relevant. HTML's suggested rendering depends on
availability, what the element represents, and rendering context. CSS
invalid images are transparent with no natural dimensions by default.
Property-specific fallback rules can apply.
[HTML image representation](https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element) ·
[HTML image rendering](https://html.spec.whatwg.org/multipage/rendering.html#images-3) ·
[CSS invalid images](https://www.w3.org/TR/css-images-3/#image-values)

Today `ReplacedElementInfoProvider` obtains the Browser-selected binding
for the owner and stored source. Layout's `ImagePresentation` carries the
selected source and exact optional `alt`. The current `IntrinsicSize`
bridge derives a ratio from available pixel dimensions. The current
inline replaced path uses the decoded intrinsic input when present.
Otherwise it calls `img_intrinsic_from_dom()` directly to derive an
`IntrinsicSize` from HTML width and height attributes. The sizing helper
uses a 300 × 150 default if no intrinsic dimensions or ratio are
available, subject to used-size constraints. The current AF6 structured
cascade emits no author presentational hints. Direct use of the DOM
dimensions is a baseline fallback, and the CSS handoff above remains
future work. Paint's `ImageProvider` supplies the image state and ready
texture or the state for a placeholder.
[AF6 cascade limits](../css/af6-cascade-ordering-winner-selection-contract.md) ·
[Typed Layout handoff](../../crates/layout/src/replaced_element.rs#L55) ·
[`IntrinsicSize`](../../crates/layout/src/replaced/intrinsic.rs#L1) ·
[Inline sizing](../../crates/layout/src/inline/replaced.rs#L68) ·
[HTML attribute fallback](../../crates/layout/src/inline/dom_attrs.rs#L30) ·
[Default-size helper](../../crates/layout/src/replaced/size.rs#L16) ·
[Paint provider and fallback](../../crates/gfx/src/paint/images.rs#L22)

## 7. Settlement, invalidation and debug evidence

[AJ9](aj9-static-page-assembly.md) certifies existing document and stylesheet
input settlement and an accepted retained frame. The pass can render an image
placeholder or an already available image. Its certificate does not establish
image operation completion. For image evidence, bind the current attachment
and selection to the pending or terminal outcome, current intrinsic metadata
or explicit unavailability, applicable invalidation and render work, and
accepted image drawing or classified fallback. A terminal local failure
can settle the dependency without successful image data. Pending image work
can coexist with accepted AJ output.

Currently image network outcomes that signal a presentation change and the
UI pump's changed result queue conservative Layout/Paint work in Browser.
The pump runs before the frame collects pending work. This path does not
establish a generation update for every image transition. A retained
replaced primitive records source, kind, and rect. A primitive or texture
handle alone cannot prove accepted image drawing. Preserve AJ9's existing
certificate and use the existing AC path to coordinate image invalidation
and accepted render evidence. [Network invalidation](../../crates/browser/src/tab/image.rs#L56) ·
[Frame pump](../../crates/browser/src/tab/ui.rs#L26) ·
[Retained primitive](../../crates/gfx/src/paint/primitives.rs#L1029) ·
[AJ9 observation](../../crates/browser/src/tab/observation.rs#L998)

Use stable document, attachment, and candidate ordering rather than worker
arrival or map iteration order. Use typed phase and outcome labels for
discovery, selection, fetch, decode, intrinsic metadata, and handoff. Report
unavailable evidence and bounded-output omissions explicitly. Default
regression snapshots omit private URLs, credentials, authored content, raw
headers and bodies, attacker-controlled decoder diagnostics, and ephemeral
backend handles. Debug snapshots are internal regression contracts. The
corresponding AK issues own new probes and qualification.
[AH8 diagnostic contract](ah8-css-resource-reference-discovery.md) ·
[Current decoder redaction regression](../../crates/browser/src/resources.rs#L471)

## 8. Later issues and milestone acceptance

| Issue | Independently closeable deliverable |
| --- | --- |
| [AK2 #1143](https://github.com/joris97jansen/borrowser/issues/1143) | HTML image discovery and ordered AH-addressed candidate records with explicit invalid and deferred outcomes. |
| [AK3 #1144](https://github.com/joris97jansen/borrowser/issues/1144) | Deterministic supported selection and fetch jobs with declared static inputs and rejection evidence. |
| [AK4 #1145](https://github.com/joris97jansen/borrowser/issues/1145) | AI-backed acquisition, response and redirect provenance, completion, resource limits, cancellation, and recoverable load results. |
| [AK5 #1146](https://github.com/joris97jansen/borrowser/issues/1146) | Typed decoder interface, explicit format policy, real decode, bounded work, artifact metadata, and recoverable typed failures. |
| [AK6 #1147](https://github.com/joris97jansen/borrowser/issues/1147) | Density-aware natural metadata, applicable authored dimension provenance, and independent fallback inputs. |
| [AK7 #1148](https://github.com/joris97jansen/borrowser/issues/1148) | Integration with computed CSS values, used replaced-element sizing, fallback layout and presentation, and end-to-end sizing regressions. When AK7 implements supported presentational-hint behavior, the required CSS-owned integration must be available or explicitly addressed. |
| [AK8 #1149](https://github.com/joris97jansen/borrowser/issues/1149) | Basic decoded-image drawing, scoped object placement and fallback, and accepted paint evidence. |
| [AK9 #1150](https://github.com/joris97jansen/borrowser/issues/1150) | Static poster and media-reference classification, poster integration where supported, and static fallback without playback. |
| [AK10 #1151](https://github.com/joris97jansen/borrowser/issues/1151) | Authored AG-compatible success, failure, and handoff fixtures, verified category commitments, accurate feature-gap status, and milestone closeout. |

[AP2](https://github.com/joris97jansen/borrowser/issues/1195) owns CSS
URL-valued property support. [AP4](https://github.com/joris97jansen/borrowser/issues/1197)
owns CSS image paint sources that can use AK artifacts. [AP3](https://github.com/joris97jansen/borrowser/issues/1196)
uses those sources for backgrounds. The effective CSS dependency-to-load
integration still needs an assigned owner and sequencing when a supported
producer exists. [AQ](https://github.com/joris97jansen/borrowser/issues/1206)
extends the media environment and responsive behavior.
[AT](https://github.com/joris97jansen/borrowser/issues/1241) owns cache and
network hardening. [AV](https://github.com/joris97jansen/borrowser/issues/1265)
owns compositor and display-list integration.

The milestone criterion for discovering and loading currently supported CSS
image references applies at AK10 closeout. Recheck the supported properties
on the AK10 candidate. If the effective subset is still empty, retain that
evidence and obtain explicit owner acceptance of the conditional criterion.
If a supported URL-valued image property exists, require evidence of
effective discovery and loading for that subset. If the owner requires a
nonempty CSS subset before AK closes, explicitly assign and sequence that
work with the relevant AP issues.

Deferred scope includes audio/video playback, controls, streaming,
timed-track playback, JavaScript media APIs, animated image timelines,
preload and lazy-loading scheduling, decode prioritization, full responsive
reevaluation, advanced CSS images, general image cache policy, and
compositor/GPU architecture. Existing egui texture use and per-tab
resource retention remain baseline implementation details. AK1 closes on
the architecture contract. Runtime image/media delivery and qualification
remain with their assigned issues.
