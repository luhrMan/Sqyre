---
paths:
  - "crates/sqyre-domain/**"
  - "crates/sqyre-fields-derive/**"
  - "crates/sqyre-serialize/**"
  - "crates/sqyre-validate/**"
  - "crates/sqyre-persist/**"
---

# Library data: types, codecs, checks, saving

Read first: `docs/examples/ui/entities.md` and `fields.md`, and invariants I1–I6, I11, I14 and I20–I23 in `structure/README.md`.

- The library changes only through `LibraryHandle::commit`, with a `Checked` from `preview`. Each change is one undo step.
- A save never holds less than was loaded unless an op deleted it. Unreadable entries survive unchanged: test load → save with broken entries.
- Names are compared and looked up by `NameKey`, never as raw strings.
- A macro runs only as a `RunnableMacro`, built at load and at commit, not on lookup.
- A new persisted field gets its wire format from `#[derive(Fields)]` and its default from `wire_default!`, and round-trips, emptied values included.
- A fixed list of words is a `string_enum!`. Facts about an action type come from its field table or one exhaustive match, with no wildcard arm.
- Whether a field is used in its value's mode is answered only by `ignores`.
- These crates have coverage floors: run `make coverage-floors`. Never lower a floor to pass.
- A format change is made directly, with no old-format reader, and raises MAJOR when saved data breaks.
