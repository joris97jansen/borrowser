# AN9 continuous fragment output

Layout owns fragmentation contexts, fragment geometry and candidate break
boundaries. CSS owns the computed break values. AN9 adds an on-demand
projection from `LayoutPhaseOutput::fragments`, using the layout pass's
text measurer and the same line engine used for the Layout-to-Paint handoff.
It works on fresh and materialized retained Layout output. Paint shares the
per-box geometry and contents clip projection and consumes the filtered line
placements from the same Layout engine. The full fragment and break diagnostic
projection is on demand.

## Continuous placement

The document context is continuous and has no root fragmentainer. Nested
[Multi-Column contexts](ao9-multi-column-layout.md) supply their own column
fragmentainers. The initial containing block continues to describe viewport
geometry. Its height supplies no pagination limit.

| Participant | Fragment output |
| --- | --- |
| Block, anonymous wrapper or flex box with used placement | One border-box fragment at its visual rectangle, carrying its own contents clip when applicable. |
| Ordinary inline | One border-box fragment per placed line slice, including slices without decoration. The line output preserves start and end edge flags. |
| Text run | The original line fragments with generated source and container IDs, advance and paint rectangles, baselines, and optional source ranges. A run can contribute several fragments. |
| Atomic inline and line-placed replacement | One border-box fragment at its admitted line placement. Prelayout with no admitted fragment supplies no physical placement. |
| Box-placed image, float or positioned box | One border-box fragment for the supported used placement. Relative offsets are reflected in the visual fragment. Deferred positioning supplies no fragment, and sticky uses its supported static placement. |

The box fragment list associates each physical placement with a frame-local
generated box ID, so a wrapping inline's fragments share the same source.
Line fragments retain their existing placement and source contract. For
descendants of a line-placed atomic, the nearest atomic box ID identifies
the prelayout coordinate space. Its own fragment anchors that space in
the parent. The source box's flow rectangle supplies the prelayout origin.
Clips belong to their box fragments. Ancestor clip composition remains
part of the consuming traversal.

## Break metadata

Placed principal block-level boxes and flex items expose their typed
`break-before`, `break-after`, and `break-inside` values. Blockified
floats carry controls as metadata. Anonymous boxes, line-placed inlines, and
absolutely positioned boxes, including fixed boxes, have no break controls.

The projection marks candidate boundaries between adjacent in-flow block
placements and between consecutive lines of an in-flow formatting host.
Out-of-flow positioned siblings do not interrupt in-flow block adjacency.
Float boundaries, flex-specific break rules, breaks at container edges and
the contents of atomic, positioned and floated subtrees are outside this
candidate model. The recorded controls and boundaries describe inputs for a
future solver. The enclosing continuous flow executes no breaks.

The internal `to_fragmentation_debug_snapshot` records context, box
geometry, clips, break controls, line fragments and candidate boundaries in
stable traversal order. Text records show placement and source evidence
without exposing text content.

## Extension points

[AQ9](aq9-single-page-print-output.md) reuses the AN9 projection inside a
single page-area fragmentainer. Multi-page flow needs a fragmentainer
sequence with available extents,
break propagation and selection, continuation state, and physical placement
of each resulting box fragment. It can reuse generated box identities and
the line fragment contract. Fragmentation-specific handling of floats,
positioned content, decorations, replaced content and clipping remains
future work. [AN10](an10-positioning-floats-fragmentation-closeout.md) records
the Paint and runtime handoff and AG coverage.

[CSS Fragmentation Level 3 §§2–4](https://www.w3.org/TR/2018/CR-css-break-3-20181204/#fragmentation-model),
4 December 2018 Candidate Recommendation.
