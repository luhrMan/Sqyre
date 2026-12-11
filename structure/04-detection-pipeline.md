# Plan 04: one image-search pipeline

**End state** (I8): blur → scale → prepare → match → peaks exists once, as
`sqyre_vision::search(SearchInput) -> SearchOutput` (region already
resolved and clamped through `CoordinateResolver`; targets; settings;
limits from `RunOptions`; match maps only when asked). The executor, Match
Check and the overlay gate call it. Vision's primitives are `pub(crate)`,
`ImageBuf` lives in ports, and `cargo deny` lets only `sqyre-vision` depend
on `sqyre-match`. Whether to prepare the search is one rule in
`SearchSettings`, not a caller's choice.

## Steps

1. `search` in vision, moved from the executor's `search/image.rs`; the
   executor calls it.
2. Match Check and then the overlay gate call it. A parity test over a
   fixture region shows all three return the same hits; any behavior
   change gets a rule in `search-detection.md` / `overlay-buttons.md`.
3. `ImageBuf` to ports, vision's primitives `pub(crate)`, `sqyre-match`
   dropped from executor and app, the `cargo deny` rule.
4. `make bench` before and after; the overlay gate's cost per tick must not
   grow.
