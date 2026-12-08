# AI / YAML macro builders import and complete safely

## Story

AI Macro Builder and YAML Macro Builder turn prompts / YAML into macros with shared validation and completion behavior.

## Rules

- `@` completion opens only while typing a token; non-ASCII text still completes.
- Import preparation validates roots and rejects db.yaml dumps.
- YAML stub expand keeps list structure (`-` dashes) and emits type lines.

## Examples

- the one where `@` completion is requested mid-token → popup opens only while typing  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::popup_opens_only_while_typing`
- the one where the prompt text has non-ASCII → completion still replaces the span  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::completion_handles_non_ascii_text`
- the one where AI import is prepared → wire keys and catalog are present; bad roots rejected  
  `Test: crates/sqyre-ui/src/macro_page/prompt_builder.rs::prepare_import_validates_and_renames`  
  `Test: crates/sqyre-ui/src/macro_page/prompt_builder.rs::prepare_import_rejects_bad_root`
- the one where a YAML stub expands → type line produced and list dashes kept  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::stub_expand_produces_type_line`  
  `Test: crates/sqyre-ui/src/macro_page/yaml_builder/mod.rs::stub_expand_keeps_list_dash`


## Out of scope

- Floater shell sizing (see [surface-sizing.md](surface-sizing.md))
- Runtime Prompt questions (see [waiting-actions.md](../runtime/waiting-actions.md))
