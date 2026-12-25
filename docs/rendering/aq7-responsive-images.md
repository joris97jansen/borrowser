# AQ7 responsive HTML images

Browser selects static HTML image resources from the committed DOM and the
validated [rendering environment](aq2-rendering-environment.md). It establishes
the environment before image reconciliation, decode pumping and frame
preparation. Ordinary images and posters can issue at publication. A responsive
winner whose selection is independent of the unknown environment can also
acquire early. Its own decode and draw authority begins with environment
establishment. Environment-sensitive owners wait without issuing a provisional
fallback. A rejected measurement leaves the established facts intact.

CSS evaluates supported picture media using its [AQ4 subset](../css/aq4-media-query-evaluation.md)
and resolves source sizes from the outer CSS viewport. An ordered sizes list
accepts positive finite `px`, `vw`, `vh`, `vmin` and `vmax` arms with optional
media conditions. A missing source sizes inherits the owning img sizes. An
empty source sizes uses the default. Unsupported, invalid, nonmatching and zero
arms are skipped. Bounded counts explain the rejected arms before the accepted
size. Viewport lengths use the AQ5 scaling order before density ranking.
The default is `100vw` on an available positive screen basis.
Unavailable or zero defaults make width candidates ineligible. A supplied
print target uses its page box for media queries. Screen viewport lengths have
no print basis. Absolute source sizes can still participate. HTML stylesheet
media admission is independent.

Positive width descriptors up to `u32::MAX` normalize using width divided by
the source size in CSS pixels. Oversized widths and unrepresentable densities
are rejected individually. A declaration with only oversized widths has no
source-size dependency. Admitted width entries or an explicit 1x suppress
the implicit img src candidate. Keep the first equal normalized density and
select the lowest density meeting DPR, or the largest available. Picture selects
the first eligible preceding source. Bare PNG and JPEG type support comes from
the decoder. A failed selected address, fetch, or decode retains its typed
failure and does not promote a losing candidate.

Selection reuses common picture gates and ranking. A statically unsupported
decoder type cannot make a fallback environment-dependent. Selection evaluates
a source's sizes only after its media and decoder type qualify and an owner
reaches that source. Omitted source sizes can
make the ranking owner-relative. The selection batch caps attributes at 16 KiB
each and charges reached attribute bytes against 10 MiB. It shares a
1,048,576-visit media evaluation budget and charges up to 16,384 owner-relative
source visits against separate work accounting. Repeated candidate and rank
work is still bounded by AK3 limits. Additional responsive selection records
and scratch are capped at 1 MiB of requested payload. The internal debug
projection keeps stable declaration and owner order, redacts source and URL
text, and reports omitted rows.

On an environment change, a compatible same-candidate binding can retain its
frozen resource identity while its normalized density changes. An authored
selection change uses the current committed base. A resource operation can be
shared by multiple owners, but each owner has independent draw authority.
Browser applies new intrinsic metadata to Layout and Paint, and changes to
selected picture hints go through CSS classification before Style. A compatible
unchanged selection preserves work. A retired issued key reselected in the
same document is unavailable with a typed retirement reason. Restoration
before the first delivery event or via another compatible owner follows AK4.

An environment-only inventory refusal revokes unverifiable responsive
attachments, restores their own authored hints and discards stale geometry
inputs. Verified environment-independent attachments survive under the same
document stamp, including established responsive owners with invariant winners.
An early invariant acquisition still needs its first environment to authorize
presentation. A later effective environment change can retry. Equal facts
and atlas-only updates leave the recorded refusal quiescent. DOM publication
uses its own committed-inventory failure and recovery rules.

The WHATWG HTML Living Standard, updated 21 December 2026 and checked
24 December 2026, compares “selected source and selected pixel density”
before resolving again. AQ7 deliberately preserves a frozen address for the
same authored winner during environment-only normalization. Zero-size
normalization to infinite density and zero natural dimensions is deferred.
Cache-preferential selection, detached general caching, layout-dependent
`sizes=auto`, additional sizes grammar and codecs, and print pagination
remain deferred. [Selection](https://html.spec.whatwg.org/multipage/images.html#selecting-an-image-source) ·
[Sizes](https://html.spec.whatwg.org/multipage/images.html#parsing-a-sizes-attribute) ·
[Environment changes](https://html.spec.whatwg.org/multipage/images.html#img-environment-changes)
