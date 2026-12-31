# AM3 Font selection

[AM3](https://github.com/joris97jansen/borrowser/issues/1164) implements the
selection boundary from the [AM1 typography contract](am1-text-fonts-line-breaking-and-typography-contract.md)
in the [Text/Fonts crate](../../crates/text/src/fonts.rs). CSS supplies the
ordered family list, computed style keyword and numeric weight from
[AM2](../css/am2-typography-property-foundation.md). A `FontRequest` borrows
that list from `ComputedStyle`. Selection uses these three inputs. Font size
is an input to subsequent measurement.

## Inventory and matching

`FontProvider` exposes the usable faces in each named family and the family
name assigned to each supported generic. A `FontFace` carries a stable
provider-local ID, a family name, a static style and a weight. Providers must
give each face a unique ID and keep it stable for the lifetime of the
inventory. The same ID can refer to a different face in another inventory.
The caller supplies the provider and retains responsibility for its lifetime.

The in-memory `FontCatalog` takes face records and generic mappings from the
caller. Tests can supply metadata for fake faces without font files. Named
lookup folds ASCII letters and compares other characters exactly. Names
retain their original spelling in the diagnostic output.

Selection follows the static subset of [CSS Fonts 4 §§5.1–5.2](https://www.w3.org/TR/2026/WD-css-fonts-4-20261203/#font-matching-algorithm)
from the December 2026 Working Draft.

1. Visit families in computed order. A quoted name such as `"serif"` goes
   through named lookup. A generic keyword such as `serif` uses the provider
   mapping. Skip unmapped generics and families without available faces.
2. Within the first usable family, choose style before weight. The order is
   normal → oblique → italic for normal; italic → oblique → normal for
   italic; and oblique → italic → normal for oblique. These orders apply to
   the supported style keywords, with the oblique angle left at its CSS default.
3. Within the best style, search for the requested weight, including fractional
   weights. For requests below 400, search weights at or below the request in
   descending order, then heavier weights in ascending order. For requests
   from 400 to 500, search from the request through 500 in ascending order,
   then lighter weights in descending order, then weights above 500 in
   ascending order. For requests above 500, search weights at or above the
   request in ascending order, then lighter weights in descending order. Use
   the lowest stable ID to break a tie.
4. If the list is exhausted, try the provider's `sans-serif` mapping with the
   same style and weight search. An absent mapping or empty default family
   returns `FontSelection::Unavailable`. Borrowser's initial CSS family list
   already contains `sans-serif`, so a match from that list is a requested
   family match. A match after exhaustion is a default-family match.

A provider can configure `serif`, `sans-serif` and `monospace` independently.
AM3 supplies no built-in mapping for `cursive`, `fantasy` or other specialized
generics. When a provider leaves them unmapped, selection continues down the
preference list.

## Diagnostics and limits

`font_selection_debug_snapshot` records the computed family list, style
and weight, each attempted family in lookup order, its usable candidates
ordered by ID, and the selected face or the unavailable result. The final
line records the family fallback outcome and whether the face substitutes a
different style or weight. This is an internal regression contract.
Normal selection borrows the request and the face and skips snapshot
generation. The catalog looks up each name in an indexed inventory and
matching scans only the faces of the selected family.

AM3's catalog takes face metadata from the caller. Host font enumeration,
full Unicode caseless lookup, localized aliases, network font loading, font
width (`font-stretch`), angled oblique, synthetic faces, variable axes and
glyph/cluster fallback remain deferred. The selection result describes
available face metadata. Font data, backend face handles, coverage and
metrics require later contracts. Layout and Paint use their current text
backend until [AM4 measurement integration](https://github.com/joris97jansen/borrowser/issues/1165).
