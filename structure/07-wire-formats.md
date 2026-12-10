# Plan 07: one wire style for every persisted entity

Status: planned. Findings: S16. Invariants: I2, I11. Scope: `sqyre-domain`
(new program entity types), `sqyre-persist/src/programs/`
(`parse.rs`, `encode.rs`, `types.rs`, `mutate.rs`), `sqyre-serialize`
(`wire_check.rs`), `sqyre-validate`.

Depends on plan 01 (broken program entries, `Database` private) and plan 06
(no persist re-exports of serialize).

## Why

| | Macros and actions | Programs and their entities |
|---|---|---|
| Types live in | `sqyre-domain` | `sqyre-persist/src/programs/types.rs` (`ProgramData`, `ProgramItem`, `ProgramPoint`, `ProgramSearchArea`, `ProgramMask`, `ProgramAtlas`) |
| Decode | typed serde (`decode_macro_from_map`) | hand-written walks over `serde_yaml::Value` (`programs/parse.rs`) |
| Encode | typed serde | hand-written, **merged into the previous raw YAML** (`to_yaml_value(&previous)`, `programs/encode.rs`) |
| Schema check | `wire_check` against the field tables, exact paths | none |
| Unreadable entry | kept as `BrokenMacro` | lost (plan 01, S1) |
| Validation | `sqyre-validate` | names only |

Effects:

- Keys and shapes of program entities are known only to the hand parser; a
  typo in `db.yaml` is ignored silently instead of reported at a path.
- The raw-YAML merge exists to keep fields the parser does not know. It is
  the reason `Database` keeps `programs` as a `Value` (S11), and it is how a
  catalog missing a program drops it (S1).
- Executor, UI and overlay read program data through persist types, so the
  model of a "program" is owned by the storage crate, not the domain.

## Decisions

- Program entities become domain types with typed serde, beside the field
  tables, so `wire_check` covers them. Each type `#[derive(Fields)]` (plan
  11 decision 10) instead of a bare `const` slice, so its table also gives
  `Fields` and `Visit`: plan 11's generated Data Editor forms walk the same
  table the wire check reads. Needs plan 11 steps 3a–3b (the derive and
  `FieldType`).
- Persist keeps `ProgramCatalog` (the indexed collection and its file
  layout), built from the domain types.
- No merge with previous YAML. Every field Sqyre writes is a typed field;
  unknown keys are a `wire_check` error at load, and the entry becomes a
  broken entry (plan 01). No compatibility path for old shapes (root
  `AGENTS.md`); `sqyre-validate` and the round-trip tests change with the
  schema.

## Steps

1. **Golden files.** Commit three real-shaped `db.yaml` fixtures (small,
   seeded General only, every entity kind) and a test that load → save is
   byte-stable today.
2. **Domain types** for each program entity kind with serde derives matching
   today's keys; round-trip tests against the fixtures.
3. **Field tables** for program entities (`#[derive(Fields)]` with
   `#[field(...)]` attributes, and `ignores` where a field depends on
   another) and `wire_check` coverage;
   report problems at `/programs/<name>/items/<item>/…`. Plan 11 Phase 5
   builds on these.
4. **Persist decodes with serde** into the domain types; delete
   `parse.rs`'s walks.
5. **Persist encodes with serde**; delete `encode.rs`'s merge and
   `to_yaml_value(&previous)`; `Database` no longer keeps raw `programs`.
6. **YAML Builder / import** use the same check for programs (today only
   macros get the layered report).

## Tests

- Golden round-trip (step 1) stays green through step 5, except where a
  step deliberately changes output; then the fixture changes in the same
  commit with the reason.
- `wire_check` tests per entity kind.
- `sqyre-serialize` floor (93) and `sqyre-persist` floor (77) hold.

## Risks

- Step 5 drops any key a user added by hand. That is intended (no
  compatibility), but it must be reported: such entries load as broken with
  the unknown key named, rather than being rewritten without it.
- `seed_general.rs` and `monitor_seed.rs` build programs; they move to the
  typed constructors in step 2.

## Done when

- Every persisted entity kind has domain types, a field table, a
  `wire_check`, and a round-trip test (I11).
- Persist has no hand-written YAML walk for entities.
