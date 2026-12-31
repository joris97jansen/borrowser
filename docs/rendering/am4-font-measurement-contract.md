# AM4 Font metrics and text measurement

[AM4](https://github.com/joris97jansen/borrowser/issues/1165) extends
[AM3 font selection](am3-font-selection-contract.md). The Text/Fonts crate
selects a static face from computed CSS and obtains parsed OpenType data by
the selected provider-local face ID. An inventory may supply data for some
or all faces. It parses each supplied font once, with a face index for font
collections. Invalid required tables or an invalid index produce a parse
error. The inventory can omit data for a face if the caller chooses to keep
its selection metadata.

## Metrics

`FontMetrics` reports CSS px at the computed font size. The em size is that
font size. Ascent and descent are nonnegative baseline distances. The
underline position retains the OpenType sign convention, with positive
coordinates above the baseline.

- Scale design units using `head.unitsPerEm`. Take ascent, descent and gap as
  a group from the `OS/2` typographic fields when `USE_TYPO_METRICS` is set,
  otherwise prefer `hhea`. Try the other group when the preferred group is
  absent or has a nonpositive ascent or positive descender. Treat negative
  line gap as zero for this horizontal subset.
- Use positive `OS/2.sxHeight` and `sCapHeight` when present. Use the
  `post` underline position and thickness together when thickness is positive.
- For unavailable metrics, use em ratios of 0.8 ascent, 0.2 descent, 0.2 gap,
  0.5 x-height, 0.7 cap height, −0.1 underline position and 0.05 underline
  thickness. Apply the relevant fallback to each missing metric or group.
  A selected face with unavailable data keeps its ID. If no face matches,
  the measured run has no face ID.
- Bound scaled metrics and normal line height to the CSS geometry range of
  16,777,216 px. The reported em size still records the computed font size.

These field definitions follow the OpenType 1.9.1
[`head`](https://learn.microsoft.com/en-us/typography/opentype/spec/head),
[`hhea`](https://learn.microsoft.com/en-us/typography/opentype/spec/hhea),
[`OS/2`](https://learn.microsoft.com/en-us/typography/opentype/spec/os2)
and [`post`](https://learn.microsoft.com/en-us/typography/opentype/spec/post)
table specifications. The ordering for invalid metrics and the em ratios are
Borrowser fallback policy.

## Advance measurement

`measure_text` takes one string and computed style. The result carries the face
ID, font metrics and total horizontal advance. The pipeline reads the Unicode
[`cmap`](https://learn.microsoft.com/en-us/typography/opentype/spec/cmap) and
sums [`hmtx`](https://learn.microsoft.com/en-us/typography/opentype/spec/hmtx)
advances in font units scaled to CSS px. A scalar without a usable mapping uses
the selected face's glyph-zero (`.notdef`) advance when available. With no
usable advance, use 0.25 em for space or no-break space and 0.6 em for other
scalars. A mapped zero advance is valid. An absent mapping table follows the
missing glyph rule. An absent horizontal metrics table uses synthetic advances
and leaves the mapping decision intact.

Repeated ordinary and no-break spaces each contribute their literal
advance. Tabs, line feeds, carriage returns and form feeds have zero advance
at this boundary. Their tab stops, transformations and break behavior belong
to whitespace and line layout. Empty input returns zero advance with the
selected face's metrics or their fallback. The advance is bounded by the CSS
geometry limit of 16,777,216 px. Measurement visits Unicode scalars in order
and uses constant auxiliary space.

`text_measurement_debug_snapshot` records face identity and availability,
metric sources, scaled metrics, input byte count, total advance and counts
for mapped advances, missing mappings, glyph-zero advances, synthetic
advances and layout controls. Coverage is unknown when face data is
unavailable. [AM5](am5-text-run-and-shaping-contract.md) adds a typed shaping
input and reports its support independently of glyph coverage. The snapshot
is an internal regression contract.

## Layout and scope

Layout's `FontTextMeasurer` adapts a caller-owned inventory into the existing
`TextMeasurer` input. Intrinsic sizing and line fitting consume advances
through that interface. Text fragments and the line strut consume font
ascent and descent, and the adapter supplies ascent plus descent plus gap
for normal line height. CSS line-height resolution and line box construction
remain Layout policy, following the ownership in the
[AM1 typography contract](am1-text-fonts-line-breaking-and-typography-contract.md)
and the model in [CSS Inline Layout 3 §5.1](https://www.w3.org/TR/2024/WD-css-inline-3-20241218/#line-height-property).
The desktop renderer still measures and draws with egui. It uses shared
synthetic baseline metrics until a paint handoff can use the same selected
face and advances.

AM4 performs scalar measurement without kerning, ligatures, shaping,
grapheme segmentation, bidi, per-glyph face selection, character or word
spacing, or outline bounds. It supplies underline metrics as data for the
later decoration handoff. AM5–AM10 cover subsequent typography contracts.

The engine-authored measurement fixture in `crates/text/tests/fixtures`
contains just tables for this contract. Its 1000-unit em carries advances for
A, B, Z (zero advance), space, no-break space and glyph zero, with distinct
`OS/2` and `hhea`
metrics and a `post` underline. It has no glyph outlines or host dependency.
Text tests exercise data extraction and deterministic fallbacks. Layout
passes the same fixture through document layout to verify line breaks and
baselines.
