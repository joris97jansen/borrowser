# Milestone AJ static document loading and page assembly

AJ10 adds an AG fixture family for the supported static HTML and CSS lifecycle.
This is the local candidate for [issue #1141](https://github.com/joris97jansen/borrowser/issues/1141)
and [Milestone AJ](https://github.com/joris97jansen/borrowser/milestone/96).
AJ10 hosted qualification, publication, and issue and milestone closure are
pending.

## Production path

| Stage | Contract and evidence |
|---|---|
| Lifecycle and authority | [AJ1 architecture](aj1-static-document-loading-and-page-assembly-contract.md) and [AJ2 lifecycle](aj2-document-load-completion-and-lifecycle-observation.md). Browser ties work to the active tab and request generation. Body completion, parser finalization, settled dependencies, and accepted rendering are distinct. |
| Main acquisition and response | [AJ3 response preparation](aj3-main-document-response-preparation.md). AI Fetch owns response selection, redirects and terminal evidence, and Browser admits the applicable response before publication. |
| Character input and DOM | [AJ4 decoding](aj4-document-character-decoding.md) and [AJ5 parsing](aj5-parsed-document-and-parser-diagnostics.md). The declared/default UTF-8 subset feeds the production parser. The parser owns tree construction and diagnostics. Browser publishes the committed tree and AH addressing together. |
| Addressing | [AH4 document addressing](ah4-document-url-and-base-state.md) and [AJ5](aj5-parsed-document-and-parser-diagnostics.md). The admitted response supplies the ordinary document URL and fallback base. The first eligible authored base controls relative resolution. The document retains its own origin. |
| Stylesheet discovery and loading | [AJ6 discovery](aj6-stylesheet-dependency-discovery.md), [AJ7 acquisition](aj7-deterministic-stylesheet-acquisition.md) and [AJ8 ordering](aj8-ordered-static-stylesheet-set.md). Browser owns attachment identity, eligibility and order. The actual Fetch outcome, byte decode, CSS parse, installation and participation are independently observable. A rejected sheet settles without contributing CSS. Fetch completion order cannot reorder the author inputs. |
| Computed style and accepted frame | [AJ9 assembly](aj9-static-page-assembly.md). AF computes the current styles. AC consumes those styles and the DOM for layout and paint. The Browser certificate borrows the active Tab through the accepted egui frame and exposes the retained artifacts, actual render trace and output. |

AJ9 merged at `5e386812655bf85fda93a4a13464f23c7bb15928` with tree
`ca63151f9f0d1f70ea5bc45a1d4b432876343913`.
[Master CI 48104786872](https://github.com/joris97jansen/borrowser/actions/runs/48104786872)
reports successful AJ9 debug, optimized, conformance and final qualification.
This identity covers the merged AJ9 baseline.

## Fixture contract

The [assembly fixtures](../../crates/conformance/fixtures/assembly/) contain
fourteen explicit declarations, local response assets, independently authored
`page.expected.json` oracles and supplementary `page.assembly.snap` debug
goldens. Every case uses real loopback Fetch, parser and stylesheet workers.
The two ordering cases each execute both causal schedules. They show actual
opposite terminal order, pending-frame rejection and identical final evidence.
The other cases cover simple and inline/external styles, main and stylesheet
redirects, an authored base, failed CSS acquisition, CSS and HTML recovery,
inert scripts, deferred media and deferred imports.

AG records document lifecycle and response, decoder and recovered DOM,
addressing, authored discovery and stylesheet outcomes/order, computed style,
retained render work and actual accepted output. Typed observations preserve
real address and identity relationships before normalizing the listener port
and instance identifiers. Independent semantic expectations and the debug
goldens are checked separately. Read the [conformance guide](../../crates/conformance/README.md)
for execution and evidence.

The request records 640 × 480. The accepted layout viewport width and the
retained layout artifact's source width must both equal the requested width.
The accepted egui output supplies the pixel scale. Height is recorded as a
request because the accepted certificate does not supply a layout viewport height.
Required diagnostics must be complete, including when a fixture expects zero.

Failure reporting keeps the primary error, cleanup errors and unresolved
ownership distinct. AG reconciles Browser cancellation and exact CSS abort
commands, rejects fresh work during retirement and validates late terminal
events against issued identities. Dispatcher joins, event-producer closure
and per-request terminal outcomes are separate evidence. Fetch request threads
are detached by the production runtime. Unresolved ownership stops subsequent
fixtures and prevents completed report publication.

```sh
make conformance-assembly
cargo run -q -p borrowser-conformance --locked -- --suite assembly assembly/redirected-stylesheet
cargo test -p borrowser-conformance --locked aj10_ -- --format pretty --color never
```

The existing hosted conformance job qualifies two debug runs of the complete
suite. The existing release job qualifies the production workspace release
binary on mixed ordering and failed stylesheet recovery. Both require verified
execution and cleanup evidence tied to the build, source and workflow. Recorded
elapsed time is checked against the particular build or CLI deadline plus the
shared supervisor’s ten-second cleanup budget. New
hosted AJ10 evidence is **NOT RUN**.

[An earlier AJ8 description](aj8-ordered-static-stylesheet-set.md#authority-and-data-flow)
reserved cross-engine resource-backed coverage for AJ10. The approved AJ10
scope is AG-compatible Borrowser-only execution against authored expectations.
Resource-backed native Chromium and AG4 reference capture are deferred.
Comparison reports retain the independent Borrowser verdict and mark the AJ
Chromium scope unsupported. Existing phase reference capture remains in force.

## Remaining work

- Image loading and decoding, font and media loading, preload and prefetch
  remain incomplete or unimplemented. AK can use AH resource addresses, AI
  acquisition and the appropriate Browser artifact installation and invalidation
  seams. An authored reference does not grant loading capability.
- HTTP cache, cookies, service workers, CORS, CSP and mixed-content policy
  remain gaps. AT can use the typed Fetch request and response, request context,
  origin and retained acquisition boundaries.
- Complete navigation/history, tabs and browsing context semantics, and form
  submission remain open. Later work can extend the existing navigation and
  document publication authority with its own lifetime and context decisions.
- JavaScript, parser-blocking and fetched scripts for execution, `document.write`,
  dynamic DOM mutation, the full event loop, and document readiness and events
  remain open. Future scripting would require separate parser, mutation,
  invalidation and context contracts.
- Legacy HTML/CSS encodings, HTML BOM/meta encoding selection, broad MIME
  sniffing, full stylesheet selection and media evaluation, recursive imports
  and CSSOM remain outside this subset. Accepted egui output qualifies the
  selected semantic rendering evidence. GPU presentation and pixel-exact
  Chromium equivalence remain outside that evidence.

See the [engine feature-gap tracker](../engine-feature-gap-tracker.md).
