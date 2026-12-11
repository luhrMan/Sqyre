# Plan 08: keep error causes

**End state** (I12): no error enum carries a `String` payload except a
`Message` variant whose rustdoc says which failures have no typed source,
so `map_err(|e| X(e.to_string()))` has nowhere to go. Causes are
`#[from]` / `#[source]`; `Clone` / `Eq` is dropped where a source forbids
it. Run Macro has `NoRoot`, `Cycle { stack }`, `DepthExceeded { max }`,
`InvalidMacro { name, source }`; the recorded colour is
`Result<Color, ColorPickError>`; `RevealPathError` is an enum or folds into
`Services`.

## Steps

One commit per crate (per file for capture), each right after the plan that
churns that crate most: capture (after 06), persist (after 01/07), update,
vision, app and ui (after 05), hotkeys (after 06), executor (after 02),
then the rest. Tests that matched message text match variants; one test
per crate walks `source()` to the original type.
