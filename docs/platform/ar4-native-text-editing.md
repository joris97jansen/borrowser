# AR4 native text control editing

[AR4 (#1220)](https://github.com/joris97jansen/borrowser/issues/1220) adds
native edits for text, search, tel, URL, email, password and textarea
controls. Inputs with missing or invalid type keywords use the HTML text
state. Number editing and the other control kinds have separate behavior.

## Commands and state

The keyboard route translates host events into insertion, backward deletion
and forward deletion commands. Browser resolves them against the current
document's typed controls. The internal `Tab` entry point also supports
setting the caret by byte offset and assigning a value. Its targets belong
to a specific committed DOM revision. After another publication, resolve
the target again. The authored attributes and textarea child text remain
the source of the default value.

User edits require an enabled, mutable control. Readonly text remains
focusable and permits caret movement. The internal assignment models
setting a value independently of user mutability, including for disabled
and readonly controls. It sets dirty value even when the sanitized value
matches the current one. An actual text change advances the revision.
A same-value assignment preserves the caret and selection. A changed
assignment places the caret at the end and clears the selection. A user
edit that changes the value also sets dirty value, even if it restores the
authored default.

| Control | Normalization |
| --- | --- |
| Text, search, tel, password | Remove CR and LF. |
| URL and single email | Remove CR and LF, then trim leading and trailing HTML ASCII whitespace. |
| Multiple email | Strip newlines from user-inserted text. Trim ASCII whitespace around each comma-separated token in the current value or an assigned value. Assigned internal token newlines are retained in the value and displayed as spaces. |
| Textarea | Normalize CRLF and CR to LF. Preserve other line breaks, including leading and trailing LF. Wrapping affects the visual lines. |

Caret movement and deletion operate on Unicode scalar boundaries in the
UTF-8 value. Existing keyboard and pointer selections still act on the
selected range during edits. The internal command interface supports a
collapsed caret. A 1 MiB command payload and growth limit bounds new live
text. An oversized authored value can still be shortened or assigned a
smaller value. These rules follow the WHATWG HTML Living Standard
§§ 4.10.5.1.2–4.10.5.1.6 and 4.10.5.4 for
[input states and assignment](https://html.spec.whatwg.org/multipage/input.html#the-input-element)
and § 4.10.11 for [textarea](https://html.spec.whatwg.org/multipage/form-elements.html#the-textarea-element).

## Rendering and diagnostics

Browser reuses the `InputStateChanged` invalidation for control presentation
changes. It schedules viewport paint and frame work. The currently supported
control boxes have value-independent outer geometry, so style and layout can
be retained. Textarea wrapping in the control viewport reads the current
text revision. Empty controls use the existing placeholder presentation.
A committed change to the input type or placeholder invalidates the corresponding
Layout presentation and Paint. A clean current value that follows an updated
default requests paint as well. Password presentation uses one bullet per Unicode scalar. Paint, pointer
hit positioning and scroll measurement use the same masked text and map
positions to the live value.

The bounded `FormControlState` snapshot shows the current value as empty,
redacted or absent, the dirty flag and the text caret offset. A nonempty
password also redacts its caret. These diagnostics are an internal regression
format.

Selection APIs, grapheme-aware editing, IME, clipboard, spellcheck, undo,
DOM events, search-specific actions, IDN display conversions, constraint
validation and textarea submission wrapping remain deferred. Later AR work
covers inherited disabledness, focus navigation and CSS state selectors.
