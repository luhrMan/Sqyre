# Plan 07: one wire style for every persisted entity

**End state** (I2, I11): every program entity kind (program, item, point,
search area, mask, atlas) is a domain type with typed serde and
`#[derive(Fields)]` (plan 11.1), so `wire_check` covers it, reporting at
`/programs/<name>/items/<item>/…`, and plan 11's walk edits it. Persist
keeps `ProgramCatalog` (indexing and file layout) over those types and has
no hand-written YAML walk and no merge with previous YAML. An unknown key
is a wire-check error at load and makes the entry broken (plan 01), with
the key named. The YAML Builder checks programs like macros.

Counts and sets are types, so no reader clamps or filters:

- `MonitorSlot` (1-based, `NonZeroU32`) on points and search areas;
  `GridSize` (rows and cols, `NonZeroU32`) on search areas and items;
  `stack_max: u32`. A zero is a wire-check error that makes the entry
  broken, like an unknown key.
- An atlas is one member list, each member with its `enabled` flag (the
  shape the Data Editor already edits).
- A program's coordinates are one map `Resolution → { scale, points,
  search_areas }`; `Resolution` is a width and height, not a `"WxH"`
  string.
- A mask's shape decides its unused geometry through `ignores` (plan 12,
  I21): radius for a rectangle, base and height for a circle.

## Steps

1. Golden `db.yaml` fixtures (every entity kind) with a byte-stable
   load → save test; a deliberate output change updates the fixture in its
   commit.
2. Domain types with `#[derive(Fields)]`, `ignores` where a field depends on
   another, and wire-check coverage; `seed_general` and `monitor_seed`
   build them, with the counts, atlas members and resolution buckets
   above. The UI's `.max(1)` clamps, `saved_point`, `saved_search_area`
   and `validate_item_grid_fields` are deleted.
3. Persist decodes and encodes with serde; delete `parse.rs`'s walks and
   `encode.rs`'s merge.
4. The YAML Builder and import use the same check for programs.
