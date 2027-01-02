# AT1 — HTTP cache, cookies, storage boundaries, and networking hardening

## Scope and status

Milestone AT defines the boundaries for HTTP response reuse, cookie state,
credential handling, network partitioning, storage lifetime, quota and eviction,
and bounded network execution. AT1 establishes the architecture for these
capabilities. AI remains the executable baseline, including inert
`Set-Cookie` response fields and the existing request admission rules.
[AI closeout](ai10-fetch-http-networking-response-handling-foundation-closeout.md)

[AT7](at7-cookie-storage.md) enables bounded, session-owned response-cookie
storage for the scoped HTTP(S) Fetch paths. [AT8](at8-cookie-request-headers.md)
adds Fetch credential policy and outbound cookie selection.

The contract applies to admitted HTTP(S) fetches. Other routes retain their
existing addressing, admission and completion contracts. Later AT work must
qualify each new behavior at the owning boundary before enabling it.

## Ownership and dependency direction

| Owner | Responsibility |
| --- | --- |
| AH URL/Origin | Owns normalized URLs, origin derivation and representation, same-origin comparison, and canonical inputs to site and storage keys where scoped. Policy owners compose keys and decide access using these inputs. [AH1](ah1-url-origin-resource-addressing-contract.md) |
| AI Fetch/Networking | Owns request admission and execution, cache lookup orchestration and cache storage decisions, cookie attachment and response-cookie processing decisions, credentials mode application, conditional request construction, hardened request/response limits, and the network error taxonomy. [AI1](ai1-fetch-http-networking-response-contract.md) |
| HTTP Cache | Owns cache entries and keys, freshness calculation, revalidation metadata and entry updates, `Vary` matching, eviction metadata, and bounded cache debug output. Fetch supplies the request and response facts and coordinates reuse, validation and storage. |
| Cookie Jar | Owns parsing individual cookie fields, storage and replacement, matching, ordering, expiration, and bounded cookie debug output. Fetch determines when an operation may consult or update the jar and supplies the effective HTTP context. |
| Browser/runtime | Owns profile/session boundary state, active storage partition selection and lifetime, retained/network debug coordination, and scoped state reset hooks for tests. It captures the issuance context and correlates results to the current document or resource. [Retained runtime contract](../rendering/ac1-retained-render-state-runtime-contract.md) |
| HTTP backend | Executes one admitted HTTP attempt and supplies wire, framing, transport and TLS facts. Backend enforcement implements the bounds assigned by Fetch. Redirect policy, cookie persistence, credential admission and HTTP cache decisions stay above this boundary. [AI4](ai4-network-backend-and-deterministic-fake-network.md) |

## Vocabulary and identity

| Term | Meaning in Borrowser |
| --- | --- |
| URL | AH's normalized address, including components such as path, query and fragment where applicable. Fetch uses AH's fragmentless retrieval identity as an input to HTTP cache lookup. |
| Origin | AH's security identity, typically a scheme/host/port tuple or an opaque identity. Opaque origins compare by identity even when their serialized forms coincide. |
| Site | A schemeful grouping for site-based policy. The ordinary domain case uses the scheme and registrable domain. Host fallback and opaque contexts require explicit rules. Same-site and same-origin are separate relationships. |
| Storage key | Identity used to scope an owner's storage namespace. It combines origin identity with applicable partitioning inputs under that capability's policy, within the runtime-selected boundary. |
| Network partition key | Identity that scopes sharing of network state within a runtime boundary. It uses explicit context such as the top-level site where policy calls for it. The exact components and treatment of opaque contexts require an integration contract. |
| Cache key | HTTP Cache identity within a network partition, based on the request method and normalized retrieval identity. Response-selected `Vary` fields govern variant matching. Eligibility, freshness and credential-related reuse restrictions are additional checks. |
| Cookie key | Cookie Jar identity for replacement and deletion, scoped to the applicable jar and partition. Name, canonical domain and path are identity inputs. Host-only scope and other attributes must be carried for matching, with exact replacement and partition rules settled by the cookie contract. |
| Profile storage | State scoped to a Browser-managed profile. A profile can hold state with several lifetimes. |
| Session storage | State scoped to a runtime-selected session lifetime. Here the term refers to an engine lifetime boundary. |
| Persistent storage | State eligible to survive restart under an explicit durability, expiry and deletion policy. |
| Ephemeral/private storage | Isolated state with a bounded lifetime and no writeback into the persistent profile. Ending the boundary discards its state. |

A key match is meaningful only within its owning subsystem and boundary.
Missing context or an opaque origin's display string must never silently select
a shared namespace. [AH origins](ah5-origin-representation-and-same-origin.md) ·
[AH resource identities](ah6-resource-addresses-and-identity-keys.md)

[AT2](at2-storage-boundaries-and-time.md) defines the implemented session
identity, top-level origin partition, request handoff, and storage clock.

## Handoffs and operating invariants

### Request, credentials, and redirects

Browser supplies the admitted operation's addressing inputs, initiator origin,
relevant site context, and issuance-bound partition. Fetch applies the scoped
credential and cache policy for that operation. Credential policy governs both
outbound attachment and acceptance of response cookies. Omit suppresses both.
Same-origin scope requires an AH same-origin check against the effective target.
A mode allowing cross-origin credentials still requires the separate cookie,
partition and security checks. AT1 introduces no new request modes in code.

Fetch reevaluates policy at each admitted redirect target using the captured
context and the effective target. Generated credentials and validators from an
earlier hop must never be copied blindly to the next hop. The jar receives the
actual response URL and eligible individual `Set-Cookie` fields. The jar owns
attribute interpretation, matching against the effective request and ordering
of eligible cookies. Fetch attaches the resulting credentials only when
permitted. A cache hit must never replay a stored `Set-Cookie` side effect.
[AI request admission](ai2-typed-fetch-request-construction.md) ·
[AI redirects](ai6-redirect-handling-limits-final-url.md)

### HTTP reuse and response delivery

Fetch queries the cache inside the captured partition. The cache matches
variants against the effective request fields and determines freshness using
explicit time inputs. Fetch decides whether it may reuse a fresh entry,
revalidate an eligible entry, or acquire a response from the network. Fetch
constructs conditional requests from the selected entry's validators. A valid
`304` updates only the selected compatible representation through the cache
boundary. Fetch then supplies the effective response with truthful provenance.
A standalone `304` supplies no representation body to a loader.

Fetch approves insertion only after the response meets storage policy and the
representation is complete. Cancellation, truncation and decoding failures
must never leave a partial entry eligible for reuse. Entry updates must preserve
consistent metadata, body and quota accounting. The later cache contract must
specify representation storage and header normalization so that a cache hit
preserves the AI body and completion contract.
[AI body integrity](ai5-real-http-response-acquisition-and-bounded-body-integrity.md) ·
[AI response handoff](ai8-response-metadata-and-loader-handoff.md)

### Loader and form integration

AJ main-document and stylesheet acquisition and AK image acquisition consume
the same cache- and cookie-aware Fetch boundary for their admitted operations.
They retain their own lifecycle, response applicability, dependency ordering,
decoding, installation and invalidation as applicable. AR form submission
produces typed request inputs, including the method, destination and body when
supported, with scoped credential and cache policy inputs. Fetch owns their
application, including any method-dependent cache behavior.

Document, stylesheet, image and form paths must never maintain private HTTP
caches or cookie jars, generate cookie headers or cache validators, interpret
`Set-Cookie`, merge `304` responses, or bypass Fetch through a second HTTP
client. Browser resource retention and decoded artifacts remain separate from
HTTP response reuse. Runtime must admit a result only for its issuing
generation and resource. Switching partitions must never redirect in-flight
state updates to the new partition. Reset and teardown must prevent retired
operations from repopulating cleared state.
[AJ1](aj1-static-document-loading-and-page-assembly-contract.md) ·
[AJ stylesheet acquisition](aj7-deterministic-stylesheet-acquisition.md) ·
[AK1](ak1-image-media-resource-loading-contract.md)

### Quota, eviction, and hardening

Runtime scopes state and its lifetime. Each store accounts for its own
bounded state and owns eviction or expiration within its applicable policy.
Cache eviction metadata and cookie expiration and ordering stay with their
owners. [AT9](at9-network-storage-quotas.md) specifies accounting units, budget
scopes, admission under pressure, deterministic tie-breaking, and reset semantics.
Expiration and eviction must preserve isolation across boundaries and keep
accounting consistent with the entries that survive.

Fetch owns execution bounds for requests, redirect chains, response headers
and framing metadata, encoded and decoded body bytes, and timeouts and
cancellation. Each bound specifies the measured quantity, enforcement point and
typed failure. Backend failures are translated at the AI boundary, preserving
known response facts and distinguishing HTTP status, admission failures,
transport failures, cancellation and limit failures. Cache reads and validation
must preserve applicable body integrity and delivery bounds. Store capacity
and per-operation limits address different resource lifetimes. Existing
per-operation timeouts and cooperative cancellation do not establish a bounded
DNS resolver, whole-Fetch deadline or process-wide quota.
[AI response integrity](ai5-real-http-response-acquisition-and-bounded-body-integrity.md) ·
[AI errors and limits](ai7-network-errors-cancellation-timeouts-resource-failures.md)

## Exclusions and extension points

AT1 is documentation only. Service Workers, Cache API, `localStorage` and
`sessionStorage` APIs, IndexedDB, `document.cookie`, other JS/storage APIs, full
CORS and CSP, full mixed-content policy, certificate UI, password manager,
and browser profile UI are outside this contract's implementation scope.

Future security policy can consume AH origin/site facts and Fetch's explicit
request, redirect and response context. Future storage APIs can use runtime
boundary and lifecycle inputs with capability-specific access and quota policy.
Future profile UI can operate through Browser/runtime lifecycle and reset
operations. These seams leave site derivation details, exact partition
composition, credential/cache defaults by operation, cookie policy,
persistence format, numeric budgets and expanded deadline guarantees to their
respective implementation contracts.

## Evidence and acceptance

- Review the ownership and handoff rules against AH, AI, AJ and AK. For each
  future loader or AR integration, trace issuance through Fetch and settlement
  through the existing typed response path. Reject consumer-side or backend-side
  cache and cookie policy.
- Future behavior changes need deterministic Fetch tests using controlled
  responses and time. Cover partition isolation, credential decisions across
  redirects, cache variation and revalidation, bounded failure without partial
  publication, and reset during in-flight work. Consumer integration tests
  should establish that the normal loading paths exercise shared Fetch policy.
- Cache and jar owners produce bounded, redacted observations of decisions and
  outcomes. Browser/runtime coordinates their association with retained state.
  Keep raw cookie values, credentials, sensitive URL components and arbitrary
  response text out of snapshots. Debug output is an internal regression
  contract.
- AT1 evidence consists of the contract, its local references and the
  documentation-only diff. The checked-in CI workflow includes AH9, AI9 and
  AJ10 conformance and aggregate qualification. Those lanes qualify executable
  source separately from the semantic review of this document.
  [CI workflow](../../.github/workflows/ci.yml)
