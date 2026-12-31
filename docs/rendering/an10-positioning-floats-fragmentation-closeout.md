# AN10 positioning, floats and fragmentation closeout

[Milestone AN](https://github.com/joris97jansen/borrowser/milestone/100) provides
positioned and floated placement and continuous fragment output for Borrowser's
static renderer. CSS supplies typed computed inputs. Layout owns containing
blocks, placement, clearance and fragments. Paint consumes the resulting
geometry and determines stacking and paint order. Browser owns invalidation
and reuse. [AN1 architecture](an1-positioning-floats-fragmentation-contract.md)

## Layout scope

| Area | Supported behavior |
| --- | --- |
| Containing blocks | Layout exposes the content-box references for normal flow, padding-box references for supported non-inline positioned ancestors, and distinct initial and fixed viewport references. It records fallback from unsupported positioned inline references and the available percentage bases. [AN3](an3-containing-block-resolution.md) |
| Relative | Physical insets shift visual geometry for supported boxes with used placement. Sibling flow retains the original geometry. [AN4](an4-relative-positioning.md) |
| Absolute | Supported boxes and images are sized and placed outside normal flow. They use the eligible ancestor's padding box or the initial containing block. Physical insets, opposing-inset fill and static fallback use the existing sizing model. [AN5](an5-absolute-positioning.md) |
| Fixed and sticky | Fixed boxes use the static viewport. Sticky boxes retain their normal-flow placement, containing block and computed inset intent. Debug output records deferred scroll adjustment. [AN6](an6-fixed-sticky-positioning.md) |
| Floats and clear | Physical left and right floats establish exclusion bands within their block formatting context. Supported inline lines fit around those bands. Physical `clear` uses earlier floats in the same context and records the clearance decision. [AN7 and AN8](an7-float-placement.md) |
| Fragmentation | Layout exposes box placements, inline slices, text fragments, per-fragment contents clips, typed break controls and candidate boundaries in continuous flow. Each line-placed atomic supplies an anchor for its own coordinate space. [AN9](an9-continuous-fragment-output.md) |

The relevant standards are CSS Positioned Layout Level 3 §§2–4 (7 October 2025
Working Draft), CSS 2.2 §§9.4–9.5 and Appendix E, and CSS Fragmentation Level 3
§§2–4 (4 December 2018 Candidate Recommendation).
[Positioning](https://www.w3.org/TR/2025/WD-css-position-3-20251007/#position-property),
[floats and clear](https://www.w3.org/TR/CSS22/visuren.html#floats),
[painting order](https://www.w3.org/TR/CSS22/zindex.html),
[fragmentation](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model)

## Paint and retained rendering

Paint and the continuous fragment projection share Layout's box geometry and
contents clips. Paint also consumes Layout's line slices, text runs and atomic
anchors. Its traversal composes ancestor clips and maps atomic coordinate spaces
at the supplied anchors. Paint uses its existing tree and stacking walks and
consumes the filtered line output from Layout. The full fragment and break
diagnostic projection is collected on demand. Positioned boxes with integer
`z-index` use the existing semantic stacking contexts.
[AB4 stacking order](ab4-stacking-context-paint-order.md)

Changes to computed position, physical insets, float, clear and break controls
invalidate retained Layout and dependent Paint. A positioned `z-index` change
currently follows the conservative relayout and repaint path. In continuous
flow a break change can replace the fragment metadata while leaving the visible
rectangles the same. A clean compatible frame can reuse both artifacts. The
runtime regression checks the work plan, fresh retained geometry and stacking,
then verifies artifact reuse on a clean frame.
[AC6 retained Layout](ac6-retained-layout-artifact-foundation.md) ·
[AC7 retained Paint](ac7-retained-paint-artifact-reuse-repaint-planning.md)

## Conformance and debug evidence

| AG fixture | Compared geometry and internal evidence |
| --- | --- |
| `layout/positioning-paint` | Relative movement with unchanged sibling flow, absolute placement through a static intermediate ancestor, and the initial containing-block fallback. Internal Paint operations assert the rectangles and order of overlapping positioned fills. |
| `layout/static-positioning` | Viewport-fixed placement and static sticky placement under a relatively shifted host. The Layout snapshot reports the viewport reference and the sticky scroll deferral. |
| `layout/float-clear-paint` | Both physical float directions, an ordinary block beside floats, and a cleared block below them. Internal snapshots assert the bands, applied clearance, displaced text and paint rectangles. |
| `layout/continuous-fragments` | Continuous block geometry with page and column controls and an intervening out-of-flow box. Internal snapshots cover break metadata, block and line candidates, wrapped inline slices and their contents clip in the Paint sequence. |

AG compares the selected border-box rectangles using its existing projection.
Containing blocks, out-of-flow roles, relative offsets, float bands, clearance,
break metadata, Paint operations and work plans are engine-specific evidence.
The fixture tests check the relevant snapshot facts and verify that the same
styles produce matching diagnostics on fresh and materialized retained Layout.
[AG5 comparison contract](../conformance/ag5-phase-comparison-projections.md)

## Follow-on work

- **AO advanced layout systems** can reuse the containing-block resolver and
  explicit participation roles when adding formatting contexts. Complete
  positioned sizing, shrink-to-fit, fragmented inline references and remaining
  float, margin-collapse and clearance interactions still need work.
- **AP paint fidelity** can extend Paint's stacking and fragment consumers for
  complete CSS painting order, including interactions with floats, inline
  fragments, additional stacking triggers and the top layer. Transforms need
  both paint support and Layout support for transform-created containing
  blocks. Anchor positioning still needs Layout rules.
- **AQ responsive and print** can supply fragmentainer constraints through the
  layout environment. Break selection, continuation, paged media, multicolumn
  layout and regions are deferred. Complete sticky scrolling and scroll
  containers need scrollport geometry and scroll-state inputs.
  [AQ print foundations](aq1-responsive-rendering-contract.md#layout-and-print)
- **AV compositor and display-list integration** can use the semantic
  placements, clipping and stacking as inputs. Compositor-layer positioning
  and GPU positioning remain deferred.

The [feature gap tracker](../engine-feature-gap-tracker.md#layout) tracks the
remaining compatibility work.
