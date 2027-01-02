# AP1 paint fidelity and visual effects architecture

[AP1](https://github.com/joris97jansen/borrowser/issues/1194) defines the
architecture for [Milestone AP](https://github.com/joris97jansen/borrowser/milestone/102).
The contract guides the later implementation issues. The baseline includes
solid box backgrounds and physical borders, rectangular overflow clips,
stacking slots, and drawing for supported HTML images and static posters.
[AA paint model](aa1-paint-model-architecture-ordering-contracts.md) ·
[AB closeout](ab8-stacking-compositing-invalidation-closeout.md) ·
[AK image painting](../platform/ak8-image-painting.md)

## Phase ownership

| Owner | Contract |
| --- | --- |
| CSS | Parse and validate visual properties, expand shorthands, cascade longhands, apply initial and inherited values, and compute typed visual values. Classify changes that affect Paint, paint order, or Layout inputs such as used border widths and containing-block participation. |
| Layout | Consume computed style and supply used box and fragment geometry, including border, padding, content and margin boxes or the used edges that define them. Own placement, containing-block geometry, overflow clip metadata and applicable transform-related layout inputs. |
| Paint | Combine current computed visual inputs, final Layout geometry and eligible image inputs. Own backgrounds, borders, shadows, CSS image paint sources, primitives, semantic paint artifacts, paint order, stacking, effect grouping, paint-space transforms, clip and mask representation, and visual debug snapshots. |
| Browser/runtime | Own retained artifact keys and lifetime, dirty propagation, repaint planning and frame acceptance. Coordinate resource loading and make eligible resources available to the frame. Collect phase-owned diagnostics and report reuse and invalidation. |
| GFX/backend execution | Translate the ordered operations and effect scopes into backend drawing. Own texture and surface representation, allocation, raster execution, and pixels where available. Paint and backend execution can share a crate while keeping their respective contracts. |

[AD7 CSS impact](../css/ad7-css-owned-invalidation-impact-classification.md) ·
[AC7 retained Paint](ac7-retained-paint-artifact-reuse-repaint-planning.md)

These boundaries apply to every AP feature. Send raw declarations through
CSS and pass typed values to consumers. Expose missing geometry and
participation facts through Layout. Resolve layer order, clip scope, effect
membership and visual fallback in Paint. Runtime schedules work from CSS
impact, resource changes and phase results. Backend adapters execute the
specified order, groups and clips. Each phase's debug projection describes
its results after the semantic decisions have been made.

## Vocabulary

| Term | Meaning in AP |
| --- | --- |
| Computed visual value | A CSS-owned value after cascade and computation, such as a border color or typed background position. It can still contain percentages whose used reference area is supplied later. |
| Layout geometry | Used box edges, fragment rectangles, coordinate relationships and layout clip inputs. They describe the placed document before paint-space effects. |
| Paint source | The content sampled for an image-oriented visual, such as a ready AK raster or a resolved procedural gradient. The existing Rust `PaintSource` type records the originating box and node. |
| Paint primitive | A typed semantic paint item such as a background fill, border, clip or text run. Its originating geometry and appearance determine what it can draw. |
| Semantic paint artifact | Paint's owned representation of primitives and ordering relationships that Browser can retain. The current `PaintArtifact` contains a paint tree, a stacking-context tree, and optional page fragment metadata. |
| Paint operation | A step during the ordered traversal and placement of primitives, such as a draw with its active clip. The traversal can also describe entry and exit of semantic scopes. |
| Effect group | An ordered span of paint work with an effect applied to its combined result, such as opacity on overlapping descendants. Membership follows Paint semantics. A group can require transient backend storage for execution. |
| Backend raster output | Pixels produced by executing the frame on a specified target. An egui shape or texture update describes drawing or upload work and provides evidence at an earlier stage. |

## Existing handoffs

- **CSS through Layout to Paint.** Layout consumes CSS-owned computed
  styles. A retained Layout result binds to the current frame's styles on
  materialization. [AL](al1-normal-flow-layout-contract.md) supplies used
  normal-flow boxes and line fragments. [AN](an1-positioning-floats-fragmentation-contract.md)
  supplies positioned and floated placement, containing-block facts,
  continuous fragments and applicable clips. [AO](ao11-advanced-layout-paint.md)
  supplies final Flex, Grid, Table and Multi-Column placements and relevant
  roles or ordering facts. Paint uses these inputs to place decorations and
  determine paint order. Containing-block selection, float avoidance,
  fragmentainer breaks and formatting-system placement belong to Layout.
  [Retained Layout](ac6-retained-layout-artifact-foundation.md) ·
  [Layout box](../../crates/layout/src/layout_box.rs) ·
  [Paint phase input](../../crates/gfx/src/paint/mod.rs)
- **AK resources to Paint.** CSS supplies effective image dependencies and
  stylesheet or declaration base provenance when the supported URL
  producer exists. Browser coordinates addressing, admitted loading,
  bounded AK decoding and current attachment validation. Paint consumes
  eligible paint-ready resources. A missing or failed background image
  layer contributes no image draw. Its layer position and the remaining
  layers and base color still follow background rules. A gradient is
  generated from computed values and its paint area without resource work.
  CSS dependency-to-load integration is a prerequisite for URL-backed
  background painting. The authored URL inventory is diagnostic.
  [AK resource contract](../platform/ak1-image-media-resource-loading-contract.md) ·
  [AH8 URL diagnostics](../platform/ah8-css-resource-reference-discovery.md) ·
  [CSS Backgrounds 3 §2.3](https://www.w3.org/TR/2024/CRD-css-backgrounds-3-20240311/#the-background-image)
- **Paint to execution.** The viewport supplies `LayoutPhaseOutput` via
  `PaintPhaseInput` and per-pass context through `PaintArgs`. Paint builds
  or uses a compatible `PaintArtifact`, binds it to the current geometry,
  and traverses the ordered sequence for immediate execution. Replay uses
  the current provider and target. Keep egui shapes, texture identifiers,
  pixels and transient surfaces in execution. Keep paint-order and clip
  semantics in the traversal. [Viewport](../../crates/gfx/src/viewport.rs) ·
  [Artifact and primitives](../../crates/gfx/src/paint/primitives.rs) ·
  [Sequence](../../crates/gfx/src/paint/sequence.rs)
- **AB and AC reuse.** [AB4](ab4-stacking-context-paint-order.md) supplies
  ordered stacking slots and [AB5](ab5-structured-paint-invalidation-model.md)
  supplies document and viewport invalidation scopes. Under
  [AC7](ac7-retained-paint-artifact-reuse-repaint-planning.md), clean reuse
  requires compatible document identity, Layout artifact, paint-style
  generation and runtime paint inputs. Paint-only changes can reuse
  compatible Layout with current styles. Changes to geometry, Layout clips
  or placement inputs invalidate dependent Paint. Resource updates must
  schedule work and invalidate the artifacts whose inputs they change.
  If a narrower repaint cannot cover old and new visual bounds, use the
  existing conservative document or viewport path.
  [Browser retained state](../../crates/browser/src/page/retained_render_state.rs)

## Milestone scope

The implementation issues define the supported subsets and prove them with
tests. The following ownership and ordering rules apply as those subsets land.

| Work | Contract and planned subset |
| --- | --- |
| CSS inputs ([AP2](https://github.com/joris97jansen/borrowser/issues/1195)) | The [AP2 CSS contract](../css/ap2-visual-properties.md) defines visual longhands, shorthand expansion, computed defaults and impact classification. Functional sRGB color computation belongs to CSS under [AP1.1](https://github.com/joris97jansen/borrowser/issues/1491). |
| Layered backgrounds ([AP3](https://github.com/joris97jansen/borrowser/issues/1196)) | Paint places the base color beneath the image layers, using the bottom layer's clip and putting the first listed image on top. Resolve supported repeat, position, size, origin and clip against Layout-supplied boxes and fragments. The positioning and painting areas are separate inputs. Scope attachment to `scroll` initially. `fixed` and `local` depend on the appropriate viewport and scroll inputs. |
| CSS images and gradients ([AP4](https://github.com/joris97jansen/borrowser/issues/1197)) | Paint resolves supported URL-backed sources through the AK resource handoff and defines scoped linear-gradient direction, stops and interpolation. Keep missing, failed and unsupported sources explicit. Radial and repeating gradients depend on the implementation scope. |
| Borders and radii ([AP5](https://github.com/joris97jansen/borrowser/issues/1198)) | Use Layout's used widths and box edges with CSS-owned side values. Paint resolves rounded contours and joins and applies the appropriate corners to backgrounds, borders, applicable overflow clips and images. |
| Shadows ([AP6](https://github.com/joris97jansen/borrowser/issues/1199)) | Paint defines box-shadow primitives and their order relative to box decorations and clips. Scoped text shadows use the final text-run geometry. Paint supplies bounds that account for the supported shadow extent. |
| Opacity and stacking ([AP7](https://github.com/joris97jansen/borrowser/issues/1200)) | Group opacity applies once to the combined output of the group, including overlapping descendants. Paint integrates the group and any required stacking context with the existing ordered slots. |
| 2D transforms ([AP8](https://github.com/joris97jansen/borrowser/issues/1201)) | Resolve the transform origin against the applicable reference box from Layout. Paint applies the ordered transform list in paint space and exposes visual bounds for repaint. Normal-flow geometry stays in its layout coordinate space. Where a supported transform changes containing-block participation or layout-facing overflow, Layout owns those inputs and geometry and CSS impact accounts for the change. |
| Filters, clips and masks ([AP9](https://github.com/joris97jansen/borrowser/issues/1202)) | Keep layout overflow facts distinct from paint clip shape and scope. Represent rounded and other scoped clips, filter order and mask inputs explicitly. Apply supported group effects in filter, clip, mask and opacity order where they combine. Classify unsupported clip paths, masks and filters explicitly. |
| Integration and evidence ([AP10](https://github.com/joris97jansen/borrowser/issues/1203)–[AP12](https://github.com/joris97jansen/borrowser/issues/1205)) | Exercise placed fragments, positioned and floated content, and advanced formatting output through the common Paint path. Cover visual behavior, retained reuse and invalidation with structural regressions and selected AG fixtures. Record implemented and deferred behavior at closeout. |

[CSS Cascade 5 §4.4, computed values](https://www.w3.org/TR/2022/CR-css-cascade-5-20220113/#computed) ·
[CSS Backgrounds 3 §§2–4, layers, borders and radii](https://www.w3.org/TR/2024/CRD-css-backgrounds-3-20240311/#backgrounds) ·
[CSS Backgrounds 3 §6.1, box shadows](https://www.w3.org/TR/2024/CRD-css-backgrounds-3-20240311/#box-shadow) ·
[CSS Images 3 §3, gradients](https://www.w3.org/TR/2023/CRD-css-images-3-20231218/#gradients) ·
[CSS Color 4 §3.3, group opacity](https://www.w3.org/TR/2026/CRD-css-color-4-20261217/#transparency) ·
[CSS Transforms 1 §3, transform rendering](https://www.w3.org/TR/2019/CR-css-transforms-1-20190214/#transform-rendering) ·
[Filter Effects 1 §2, compositing](https://www.w3.org/TR/2018/WD-filter-effects-1-20181218/#placement) ·
[CSS Masking 1 §2, effect order](https://www.w3.org/TR/2014/CR-css-masking-1-20140826/#placement)

## Regression evidence

CSS tests assert computed values, shorthand and invalid-input behavior, and
impact classification. Layout tests establish geometry, clipping inputs and
fragment placement. Paint snapshots assert ordered primitives, source
outcomes, clip scopes, effect groups and bounds from equivalent typed inputs.
Fresh and retained frames should give equivalent semantic results for
equivalent inputs. Browser tests assert reuse on a clean frame and the
required recomputation after style, geometry or resource changes. Stable
traversal order supplies the snapshot sequence. Exclude backend handles and
private resource addresses from snapshots, which serve as internal regression
contracts.

[AP11](https://github.com/joris97jansen/borrowser/issues/1204) uses structural
evidence as the CI baseline. AG fixtures identify the observation they
compare on accepted frames. Shape and operation evidence supports claims
about execution inputs. Any pixel comparison needs a specified raster target,
scale, fonts where relevant, and reproducible comparison rules. Document
raster deferrals when that target cannot be made stable.
[AA8 structural snapshots](aa8-paint-debug-visual-regression-surface.md) ·
[AG phase comparisons](../conformance/ag5-phase-comparison-projections.md) ·
[AG fixture metadata](../conformance/ag6-fixture-discovery-and-metadata.md)

## Deferred scope and extension points

- [Milestone AV](https://github.com/joris97jansen/borrowser/issues/1265) can
  consume Paint's ordered operations, clip and effect scopes, and conservative
  visual bounds as inputs to a display list, damage tracking and raster
  planning. Compositor and GPU layers, a retained scene graph beyond the
  existing semantic paint artifacts, and full dirty-region rasterization are
  outside AP. Browser/runtime owns retained lifetime and future work planning.
- Later visual work can add typed CSS values, Paint sources and effect
  operations through these handoffs. Full masking, blending, filtering and
  color management, 3D transforms, animations and transitions, and
  cross-platform pixel equivalence are outside AP.
- An SVG engine, canvas, WebGL and video rendering or playback require
  separate producer and execution contracts. Static HTML poster painting
  continues through the AK image path.

[Paint and GFX feature gaps](../engine-feature-gap-tracker.md#paint--gfx)
