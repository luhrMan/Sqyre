# Plan 07: one wire style for every persisted entity

**End state** (I2, I11): every program entity kind (program, item, point,
search area, mask, atlas) is a domain type with typed serde and
`#[derive(Fields)]` (plan 11.1), so `wire_check` covers it, reporting at
`/programs/<name>/items/<item>/…`, and plan 11's walk edits it. Persist
keeps `ProgramCatalog` (indexing and file layout) over those types and has
no hand-written YAML walk and no merge with previous YAML. An unknown key
is a wire-check error at load and makes the entry broken (plan 01), with
the key named. The YAML Builder checks programs like macros.

## Steps

1. Golden `db.yaml` fixtures (every entity kind) with a byte-stable
   load → save test; a deliberate output change updates the fixture in its
   commit.
2. Domain types with `#[derive(Fields)]`, `ignores` where a field depends on
   another, and wire-check coverage; `seed_general` and `monitor_seed`
   build them.
3. Persist decodes and encodes with serde; delete `parse.rs`'s walks and
   `encode.rs`'s merge.
4. The YAML Builder and import use the same check for programs.
