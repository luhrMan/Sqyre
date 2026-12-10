//! Validation helpers for macro entries and actions.

use sqyre_domain::{
    collect_known_variable_names, evaluate_expression, parse_hex_color, Action, ActionKind,
    ActionType, Bounded, ConditionBlock, ConditionClause, CoordinateRef, EntityKind, Key, Macro,
    NameRule, NavChords, ResolveError, ScalarValue, VariableStore, WaitMode,
};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum ValidateError {
    #[error("name cannot be empty")]
    EmptyName,
    /// The name is one Sqyre gives an entity of this kind itself.
    #[error("“{name}” is reserved for {}", reserved.held_by)]
    Reserved {
        name: String,
        reserved: &'static sqyre_domain::ReservedName,
    },
    #[error("invalid variable: {0}")]
    InvalidVariable(String),
    /// Variable-reference / scalar-coercion failure while validating.
    #[error(transparent)]
    Resolve(#[from] sqyre_domain::ResolveError),
    /// `sqyre_domain::KeyError` (failsafe chord / continue-key rules).
    #[error(transparent)]
    Key(#[from] sqyre_domain::KeyError),
    /// A bounded number lies outside its [`sqyre_domain`] range.
    #[error("{}: {} must be between {} and {}", action.label().to_lowercase(), field.label, field.min, field.max)]
    OutOfRange { action: ActionType, field: Bounded },
    #[error("{0}")]
    Message(String),
}

/// `Err(OutOfRange)` unless `value` lies in `field`'s range (NaN is out).
fn check_bounded(field: Bounded, action: ActionType, value: impl Into<f64>) -> Result<()> {
    if field.contains(value.into()) {
        Ok(())
    } else {
        Err(ValidateError::OutOfRange { action, field })
    }
}

pub type Result<T> = std::result::Result<T, ValidateError>;

/// `base`, or `base 2`, `base 3`, … — the first name `exists` rejects.
pub fn unique_name(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_string();
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|candidate| !exists(candidate))
        .unwrap_or_default()
}

/// Characters illegal in Windows filenames. Linux forbids `/` and NUL (included here /
/// via the control-char check). Used for any catalog name that becomes a path component
/// under `images/` (programs, items, search areas, masks, collections, icon variants, …).
pub const FS_FORBIDDEN_FILENAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// True when `name` is safe to use as a catalog entity name: a single safe
/// path component under a managed directory, and free of the `~` catalog
/// key delimiter.
///
/// Rejects empty/whitespace names, `.` / `..`, Windows/Linux forbidden filename characters,
/// absolute forms, trailing `.`, reserved Windows device names, and control chars so catalog
/// keys cannot escape `images/` via join + `remove_dir_all` / rename, and cannot produce
/// empty or extensionless files (e.g. `:` Alternate Data Streams on Windows).
pub fn is_safe_fs_entity_name(name: &str) -> bool {
    validate_entity_name(name).is_ok()
}

/// Filename-level rules for a single path component under a managed directory:
/// everything [`validate_entity_name`] checks except the `~` catalog-key
/// delimiter, which is legal in filenames (icon files are `item~variant.png`).
/// Use for joining literal filenames; catalog entity names go through
/// [`validate_entity_name`].
pub fn validate_fs_component_name(name: &str) -> Result<()> {
    // Windows strips trailing spaces and periods when creating files, so
    // "Item " and "Item" alias the same on-disk name. Reject rather than
    // silently trim: callers join the original string, not this copy.
    if name != name.trim() {
        return Err(ValidateError::Message(
            "name cannot start or end with whitespace".into(),
        ));
    }
    if name.is_empty() {
        return Err(ValidateError::EmptyName);
    }
    if name == "." || name == ".." {
        return Err(ValidateError::Message(
            "name cannot be \".\" or \"..\"".into(),
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(ValidateError::Message(
            "name cannot be an absolute path".into(),
        ));
    }
    if let Some(c) = name
        .chars()
        .find(|c| *c == '\0' || c.is_control() || FS_FORBIDDEN_FILENAME_CHARS.contains(c))
    {
        return Err(ValidateError::Message(format!(
            "name cannot contain forbidden file character {c:?} (disallowed: < > : \" / \\ | ? * and controls)"
        )));
    }
    // Windows strips / rejects trailing periods in file names.
    if name.ends_with('.') {
        return Err(ValidateError::Message(
            "name cannot end with a period".into(),
        ));
    }
    if is_windows_reserved_device_name(name) {
        return Err(ValidateError::Message(format!(
            "name {name:?} is a reserved Windows device name"
        )));
    }
    Ok(())
}

/// Check `name` as a name for an entity of `kind`: the kind's
/// [`NameRule`] and its reserved names. The one name check for every kind.
pub fn validate_name(kind: EntityKind, name: &str) -> Result<()> {
    let spec = kind.spec();
    match spec.name_rule {
        NameRule::FileName => validate_entity_name(name)?,
        NameRule::NamedAfterAnother => {
            if name.trim().is_empty() {
                return Err(ValidateError::EmptyName);
            }
        }
    }
    if let Some(reserved) = spec.reservation(name) {
        return Err(ValidateError::Reserved {
            name: name.to_string(),
            reserved,
        });
    }
    Ok(())
}

/// Whether `name` is reserved for an entity of `kind` that Sqyre creates.
pub fn is_reserved_name(kind: EntityKind, name: &str) -> bool {
    kind.spec().reservation(name).is_some()
}

/// Catalog entity name (program, item, search area, mask, collection, variant):
/// [`validate_fs_component_name`] plus the `~` catalog-key delimiter.
pub fn validate_entity_name(name: &str) -> Result<()> {
    validate_fs_component_name(name)?;
    // `~` separates program~entity (and item~variant) composite catalog keys.
    // A name containing it makes keys unparseable at split sites and lets
    // prefix-based program renames corrupt another program's entities.
    if name.contains(sqyre_domain::PROGRAM_DELIMITER) {
        return Err(ValidateError::Message(format!(
            "name cannot contain {:?} (catalog key delimiter)",
            sqyre_domain::PROGRAM_DELIMITER
        )));
    }
    Ok(())
}

/// `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9` (optionally with an extension).
fn is_windows_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn parse_positive_i32(s: &str) -> Result<i32> {
    let s = s.trim();
    if s.is_empty() {
        return Err(ValidateError::Message("must be a positive integer".into()));
    }
    let v: i32 = s
        .parse()
        .map_err(|_| ValidateError::Message(format!("must be a positive integer: {s:?}")))?;
    if v <= 0 {
        return Err(ValidateError::Message(format!(
            "must be a positive integer: {s:?}"
        )));
    }
    Ok(v)
}

pub fn parse_non_negative_i32(s: &str) -> Result<i32> {
    let s = s.trim();
    if s.is_empty() {
        return Err(ValidateError::Message(
            "must be a non-negative integer".into(),
        ));
    }
    let v: i32 = s
        .parse()
        .map_err(|_| ValidateError::Message(format!("must be a non-negative integer: {s:?}")))?;
    if v < 0 {
        return Err(ValidateError::Message(format!(
            "must be a non-negative integer: {s:?}"
        )));
    }
    Ok(v)
}

/// Item grid cols/rows > 0 and stack_max ≥ 0.
pub fn validate_item_grid_fields(cols: &str, rows: &str, stack_max: &str) -> Result<()> {
    parse_positive_i32(cols).map_err(|e| ValidateError::Message(format!("cols: {e}")))?;
    parse_positive_i32(rows).map_err(|e| ValidateError::Message(format!("rows: {e}")))?;
    parse_non_negative_i32(stack_max)
        .map_err(|e| ValidateError::Message(format!("stack max: {e}")))?;
    Ok(())
}

/// When all four coords are numeric literals, require positive width/height.
/// Variable refs (`${…}`) skip the bounds check.
pub fn validate_search_area_literal_bounds(
    left: &str,
    top: &str,
    right: &str,
    bottom: &str,
) -> Result<()> {
    let Some(lx) = parse_coord_literal(left) else {
        return Ok(());
    };
    let Some(ty) = parse_coord_literal(top) else {
        return Ok(());
    };
    let Some(rx) = parse_coord_literal(right) else {
        return Ok(());
    };
    let Some(by) = parse_coord_literal(bottom) else {
        return Ok(());
    };
    let (lx, rx) = if lx <= rx { (lx, rx) } else { (rx, lx) };
    let (ty, by) = if ty <= by { (ty, by) } else { (by, ty) };
    let w = rx - lx;
    let h = by - ty;
    if w <= 0 || h <= 0 {
        return Err(ValidateError::Message(format!(
            "invalid search area (width={w} height={h}); need positive dimensions"
        )));
    }
    if w > 1 << 16 || h > 1 << 16 {
        return Err(ValidateError::Message(format!(
            "search area dimensions too large ({w}x{h})"
        )));
    }
    Ok(())
}

fn parse_coord_literal(s: &str) -> Option<i32> {
    let s = s.trim();
    if s.is_empty() || sqyre_domain::varref::contains(s) {
        return None;
    }
    if let Ok(i) = s.parse::<i32>() {
        return Some(i);
    }
    s.parse::<f64>().ok().map(|f| f as i32)
}

pub fn validate_variable_name(name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ValidateError::EmptyName);
    }
    if name.contains(['$', '{', '}']) {
        return Err(ValidateError::InvalidVariable(
            "must not contain $, {, or }".into(),
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(ValidateError::InvalidVariable(
            "must not contain control characters".into(),
        ));
    }
    if sqyre_domain::is_reserved_runtime_variable_name(name) {
        return Err(ValidateError::InvalidVariable(format!(
            "{name:?} is a reserved runtime builtin name"
        )));
    }
    Ok(())
}

/// True when `name` looks like an expression rather than a plain identifier
/// (assignment-name check; arithmetic detection for names is broader — see
/// [`looks_like_arithmetic`]).
pub fn looks_like_expression(name: &str) -> bool {
    let t = name.trim();
    if t.is_empty() {
        return false;
    }
    t.contains(['+', '-', '*', '/', '(', ')', '%']) || sqyre_domain::varref::contains(t)
}

pub fn validate_variable_assignment_name(name: &str) -> Result<()> {
    validate_variable_name(name)?;
    if looks_like_expression(name) {
        return Err(ValidateError::InvalidVariable(
            "must be a simple variable name, not an expression".into(),
        ));
    }
    Ok(())
}

/// Outcome of validating a variable entry value in the UI.
/// Warnings (unknown `{var}`) do not block submit; errors do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryValidation {
    pub warning: String,
    pub error: String,
}

impl EntryValidation {
    pub fn blocks_submit(&self) -> bool {
        !self.error.is_empty()
    }
}

/// Warning when text references undefined variables.
pub fn unknown_variable_warning(text: &str, macro_: Option<&Macro>) -> String {
    let Some(macro_) = macro_ else {
        return String::new();
    };
    if text.trim().is_empty() {
        return String::new();
    }
    let known = collect_known_variable_names(macro_);
    let mut unknown: Vec<String> = Vec::new();
    for name in sqyre_domain::varref::names(text) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if !sqyre_domain::is_known_variable(&known, name) {
            unknown.push(name.to_string());
        }
    }
    unknown.sort();
    unknown.dedup();
    match unknown.as_slice() {
        [] => String::new(),
        [one] => format!("unknown variable {one:?}"),
        many => format!("unknown variables: {}", many.join(", ")),
    }
}

/// Whether text will be evaluated as arithmetic at runtime (re-exported from domain).
pub use sqyre_domain::looks_like_arithmetic;

/// Parse/evaluate with placeholders for missing vars.
/// Does not mutate the caller's runtime store — works on a scratch clone.
/// When `macro_` is `None`, still validates literal/arithmetic structure on an empty scratch
/// (so `"1 + "` blocks even with no active macro).
fn validate_expression_structure(expr: &str, macro_: Option<&Macro>) -> Result<()> {
    if expr.trim().is_empty() {
        return Ok(());
    }

    let mut vars = match macro_ {
        Some(m) => scratch_variables(m),
        None => VariableStore::new(),
    };
    // Seed missing refs as 0 so structure (not unknown-var) is what we check.
    for name in sqyre_domain::varref::names(expr) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if vars.get(name).is_none() {
            vars.set(name, ScalarValue::Int(0));
        }
    }
    evaluate_expression(expr, &vars)?;
    Ok(())
}

/// Runtime variables for `macro_`, falling back to declared initial values for any
/// decl not yet present in its live store (e.g. never-initialized macros).
fn scratch_variables(macro_: &Macro) -> VariableStore {
    let mut vars = VariableStore::new();
    for d in &macro_.variable_decls {
        let name = d.name.trim();
        if name.is_empty() || d.initial_value.trim().is_empty() {
            continue;
        }
        vars.set(name, d.initial_stored_value());
    }
    for (name, val) in macro_.variables.iter() {
        vars.set(name, val.clone());
    }
    vars
}

/// Live expression preview for Set-value editing.
///
/// Returns `Ok("")` for empty input; `Ok("= …")` when all refs have values;
/// `Ok("valid (result depends on runtime values)")` when refs are missing/unknown;
/// `Err` when the expression is structurally invalid.
pub fn preview_calculate(expr: &str, macro_: &Macro) -> std::result::Result<String, ResolveError> {
    if expr.trim().is_empty() {
        return Ok(String::new());
    }

    let mut vars = scratch_variables(macro_);

    let mut runtime_dependent = false;
    for name in sqyre_domain::varref::names(expr) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if vars.get(name).is_none() {
            vars.set(name, ScalarValue::Int(0));
            runtime_dependent = true;
        }
    }

    let res = evaluate_expression(expr, &vars)?;
    if runtime_dependent || !unknown_variable_warning(expr, Some(macro_)).is_empty() {
        return Ok("valid (result depends on runtime values)".into());
    }
    Ok(format!("= {}", format_preview_number(res)))
}

fn format_preview_number(f: f64) -> String {
    // Format floats with default precision (no trailing zeros).
    if f.fract() == 0.0 && f.is_finite() && f.abs() <= i64::MAX as f64 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// Set-variable value: plain text allowed; invalid arithmetic blocks.
pub fn validate_set_variable_value(text: &str, macro_: Option<&Macro>) -> EntryValidation {
    if text.trim().is_empty() {
        return EntryValidation::default();
    }
    let mut v = EntryValidation {
        warning: unknown_variable_warning(text, macro_),
        error: String::new(),
    };
    if looks_like_arithmetic(text) {
        if let Err(e) = validate_expression_structure(text, macro_) {
            v.error = e.to_string();
        }
    }
    v
}

/// Warning-only check for `{variable}` references.
pub fn validate_variable_references(text: &str, macro_: Option<&Macro>) -> EntryValidation {
    EntryValidation {
        warning: unknown_variable_warning(text, macro_),
        error: String::new(),
    }
}

/// Numeric field: empty, literal number, or valid arithmetic.
pub fn validate_numeric_expression(text: &str, macro_: Option<&Macro>) -> EntryValidation {
    if text.trim().is_empty() {
        return EntryValidation::default();
    }
    let mut v = EntryValidation {
        warning: unknown_variable_warning(text, macro_),
        error: String::new(),
    };
    if let Err(e) = validate_expression_structure(text, macro_) {
        v.error = e.to_string();
    }
    v
}

fn variable_binding_label(name: &str, role: sqyre_domain::BindingRole) -> String {
    role.validate_label(name)
}

fn yaml_string_value(v: &sqyre_domain::ScalarValue) -> Option<&str> {
    match v {
        sqyre_domain::ScalarValue::String(s) => Some(s.as_str()),
        _ => None,
    }
}

fn validate_continue_key(keys: &[Key]) -> Result<()> {
    sqyre_domain::validate_continue_key(keys).map_err(ValidateError::from)
}

fn validate_coordinate_ref(label: &str, field: &str, coord: &CoordinateRef) -> Result<()> {
    if coord.is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: set a {field} before saving"
        )));
    }
    // Catalog refs are `program~entity` (or legacy bare names), resolved at runtime —
    // not math expressions. Do not run expression evaluation on them.
    Ok(())
}

fn require_search_area(label: &str, search_area: &CoordinateRef) -> Result<()> {
    if search_area.is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: set a search area"
        )));
    }
    Ok(())
}

fn validate_scalar_field(label: &str, value: &ScalarValue, macro_: Option<&Macro>) -> Result<()> {
    if let ScalarValue::String(s) = value {
        let v = validate_numeric_expression(s, macro_);
        if v.blocks_submit() {
            return Err(ValidateError::Message(format!("{label}: {}", v.error)));
        }
    }
    Ok(())
}

fn validate_scalar_expression_field(
    label: &str,
    value: &ScalarValue,
    macro_: Option<&Macro>,
) -> Result<()> {
    if let Some(text) = yaml_string_value(value) {
        if looks_like_arithmetic(text) {
            validate_expression_structure(text, macro_)
                .map_err(|e| ValidateError::Message(format!("{label}: {e}")))?;
        }
    }
    Ok(())
}

fn validate_condition_block(
    label: &str,
    block: &ConditionBlock,
    macro_: Option<&Macro>,
) -> Result<()> {
    if block.clauses.is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: add at least one condition clause"
        )));
    }
    for (i, clause) in block.clauses.iter().enumerate() {
        let clause_label = if block.clauses.len() == 1 {
            label.to_string()
        } else {
            format!("{label} clause {}", i + 1)
        };
        validate_condition_clause(&clause_label, clause, macro_)?;
    }
    Ok(())
}

fn validate_condition_clause(
    label: &str,
    clause: &ConditionClause,
    macro_: Option<&Macro>,
) -> Result<()> {
    let left = clause.left.as_display();
    if left.trim().is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: left operand cannot be empty"
        )));
    }
    if !clause.operator.is_unary() {
        let right = clause.right.as_display();
        if right.trim().is_empty() {
            return Err(ValidateError::Message(format!(
                "{label}: right operand required for `{}`",
                clause.operator
            )));
        }
    }
    validate_scalar_expression_field(&format!("{label} left"), &clause.left, macro_)?;
    if !clause.operator.is_unary() {
        validate_scalar_expression_field(&format!("{label} right"), &clause.right, macro_)?;
    }
    Ok(())
}

fn validate_nav_chords(label: &str, chords: &NavChords) -> Result<()> {
    validate_chord_keys(&format!("{label} up"), &chords.up)?;
    validate_chord_keys(&format!("{label} down"), &chords.down)?;
    validate_chord_keys(&format!("{label} left"), &chords.left)?;
    validate_chord_keys(&format!("{label} right"), &chords.right)?;
    validate_chord_keys(&format!("{label} select"), &chords.select)?;
    Ok(())
}

fn validate_chord_keys(label: &str, keys: &[Key]) -> Result<()> {
    if keys.is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: record a chord before saving"
        )));
    }
    Ok(())
}

fn validate_target_color(label: &str, target_color: &str) -> Result<()> {
    if target_color.trim().is_empty() {
        return Err(ValidateError::Message(format!(
            "{label}: set a target color"
        )));
    }
    if !sqyre_domain::varref::contains(target_color) && parse_hex_color(target_color).is_none() {
        return Err(ValidateError::Message(format!(
            "{label}: invalid color {target_color:?} (use #RRGGBB or variable ref)"
        )));
    }
    Ok(())
}

/// How strictly to validate an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionValidationMode {
    /// Fields that must be sound to keep the action in the tree (edit Save,
    /// paste, undo). Incomplete-but-editable cases (e.g. image search with no
    /// target items or search area) are allowed; the tree surfaces those via
    /// [`validate_action`].
    Persist,
    /// Full readiness check for run gates and per-row tree diagnostics.
    Complete,
}

/// Checks minimum fields required to run an action (and for tree diagnostics).
///
/// Image search with no target items or search area fails here so the macro tree
/// can show the error; use [`validate_action_persist`] when applying an edit Save.
///
/// `macro_` enables Set expression structure checks; when
/// `None`, those structure checks are skipped (empty-expression / name rules
/// still apply).
pub fn validate_action(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_with(action, macro_, ActionValidationMode::Complete)
}

/// Like [`validate_action`], but allows incomplete image-search targets and an
/// unset search area so the user can save and fix them later (tree still flags
/// via [`validate_action`]).
pub fn validate_action_persist(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_with(action, macro_, ActionValidationMode::Persist)
}

fn validate_action_with(
    action: &Action,
    macro_: Option<&Macro>,
    mode: ActionValidationMode,
) -> Result<()> {
    for b in action.variable_bindings() {
        if b.name.trim().is_empty() {
            continue;
        }
        validate_variable_assignment_name(&b.name).map_err(|e| {
            ValidateError::Message(format!("{}: {e}", variable_binding_label(&b.name, b.role)))
        })?;
    }

    match &action.kind {
        ActionKind::Loop { count, .. } => {
            validate_scalar_field("loop count", count, macro_)?;
        }
        ActionKind::While { condition, .. } => {
            validate_condition_block("while", condition, macro_)?;
        }
        ActionKind::Conditional { condition, .. } => {
            validate_condition_block("conditional", condition, macro_)?;
        }
        ActionKind::ImageSearch(d) => {
            validate_wait_config("image search", ActionType::ImageSearch, &d.detection.wait)?;
            check_bounded(Bounded::BLUR, ActionType::ImageSearch, d.blur)?;
            check_bounded(
                Bounded::MATCH_SCALE_PERCENT,
                ActionType::ImageSearch,
                d.match_scale_percent,
            )?;
            check_bounded(
                Bounded::MATCH_TOLERANCE,
                ActionType::ImageSearch,
                d.tolerance,
            )?;
            if mode == ActionValidationMode::Complete {
                let mut issues = Vec::new();
                if d.search_area.is_empty() {
                    issues.push("set a search area");
                }
                let has_targets = d.targets.iter().any(|t| !t.trim().is_empty());
                let has_include_tag = d
                    .target_tags
                    .iter()
                    .any(|t| sqyre_domain::parse_tag_filter(t).is_some_and(|(include, _)| include));
                if !has_targets && !has_include_tag {
                    issues.push("add at least one target item or include (+ ) tag");
                }
                if !issues.is_empty() {
                    return Err(ValidateError::Message(format!(
                        "image search: {}",
                        issues.join("; ")
                    )));
                }
            }
        }
        ActionKind::Ocr(d) => {
            validate_wait_config("ocr", ActionType::Ocr, &d.detection.wait)?;
            if mode == ActionValidationMode::Complete {
                require_search_area("ocr", &d.search_area)?;
            }
            check_bounded(Bounded::BLUR, ActionType::Ocr, d.blur)?;
            check_bounded(Bounded::OCR_THRESHOLD, ActionType::Ocr, d.min_threshold)?;
            check_bounded(Bounded::OCR_RESIZE, ActionType::Ocr, d.resize)?;
        }
        ActionKind::FindPixel(d) => {
            validate_target_color("find pixel", &d.target_color)?;
            validate_wait_config("find pixel", ActionType::FindPixel, &d.detection.wait)?;
            check_bounded(
                Bounded::COLOR_TOLERANCE,
                ActionType::FindPixel,
                d.color_tolerance,
            )?;
            if mode == ActionValidationMode::Complete {
                require_search_area("find pixel", &d.search_area)?;
            }
        }
        ActionKind::ForEachRow {
            sources,
            start_row,
            end_row,
            ..
        } => {
            if sources.is_empty() || sources.iter().all(|s| s.source.trim().is_empty()) {
                return Err(ValidateError::Message(
                    "for each row: add at least one source column".into(),
                ));
            }
            validate_scalar_field("for each row start row", start_row, macro_)?;
            validate_scalar_field("for each row end row", end_row, macro_)?;
        }
        ActionKind::ForEachCell { cells, .. } => {
            if mode == ActionValidationMode::Complete {
                if cells.is_empty() {
                    return Err(ValidateError::Message(
                        "for each cell: select a search-area cell range".into(),
                    ));
                }
                if !cells.is_collection() {
                    return Err(ValidateError::Message(
                        "for each cell: cells must be a search-area cell range (not a whole search area)"
                            .into(),
                    ));
                }
            }
            validate_coordinate_ref("for each cell", "cells", cells)?;
        }
        ActionKind::Wait {
            mode: WaitMode::Timed,
            time,
            ..
        } => {
            validate_scalar_field("wait time", time, macro_)?;
        }
        ActionKind::Wait {
            mode: WaitMode::ContinueKey,
            continue_key,
            ..
        } => {
            validate_continue_key(continue_key)?;
        }
        ActionKind::Prompt { questions, .. } => {
            if questions.is_empty() {
                return Err(ValidateError::Message(
                    "prompt: add at least one question".into(),
                ));
            }
            for (i, q) in questions.iter().enumerate() {
                let n = i + 1;
                if q.variable_name.trim().is_empty() {
                    return Err(ValidateError::Message(format!(
                        "prompt: question {n} needs a variable name"
                    )));
                }
                validate_variable_assignment_name(&q.variable_name)
                    .map_err(|e| ValidateError::Message(format!("prompt question {n}: {e}")))?;
            }
        }
        ActionKind::Move {
            point,
            smooth_delay_ms,
            ..
        } => {
            validate_coordinate_ref("move", "point", point)?;
            check_bounded(Bounded::SMOOTH_DELAY, ActionType::Move, *smooth_delay_ms)?;
        }
        ActionKind::Click { .. } => {}
        ActionKind::Key { .. } => {}
        ActionKind::Type { delay_ms, .. } => {
            check_bounded(Bounded::TYPE_DELAY, ActionType::Type, *delay_ms)?;
        }
        ActionKind::SetVariable { assignments } => {
            if assignments.is_empty() {
                return Err(ValidateError::Message(
                    "set variable: add at least one assignment".into(),
                ));
            }
            for a in assignments {
                validate_variable_assignment_name(&a.variable_name)
                    .map_err(|e| ValidateError::Message(format!("set variable: {e}")))?;
                if let Some(text) = yaml_string_value(&a.value) {
                    let v = validate_set_variable_value(text, macro_);
                    if v.blocks_submit() {
                        return Err(ValidateError::Message(format!("set variable: {}", v.error)));
                    }
                }
            }
        }
        ActionKind::SaveVariable {
            variable_name,
            destination,
            ..
        } => {
            if variable_name.trim().is_empty() {
                return Err(ValidateError::Message(
                    "save variable: choose a variable".into(),
                ));
            }
            validate_variable_assignment_name(variable_name)
                .map_err(|e| ValidateError::Message(format!("save variable: {e}")))?;
            if destination.trim().is_empty() {
                return Err(ValidateError::Message(
                    "save variable: set a destination path or clipboard".into(),
                ));
            }
        }
        ActionKind::FocusWindow { previous: true, .. } => {}
        ActionKind::FocusWindow {
            process_path,
            window_title,
            previous: false,
        } => {
            if process_path.trim().is_empty() {
                return Err(ValidateError::Message(
                    "focus window: set an executable path".into(),
                ));
            }
            if window_title.trim().is_empty() {
                return Err(ValidateError::Message(
                    "focus window: set a window title".into(),
                ));
            }
        }
        ActionKind::RunMacro { macro_name } => {
            if macro_name.trim().is_empty() {
                return Err(ValidateError::Message(
                    "run macro: choose a macro name".into(),
                ));
            }
        }
        ActionKind::NavigateSelect(data) => {
            validate_nav_chords("navigate select", &data.chords)?;
        }
        ActionKind::NavigateKey { chord, .. } => {
            validate_chord_keys("navigate key", chord)?;
        }
        ActionKind::LoopJump { .. } => {}
    }
    Ok(())
}

fn validate_wait_config(
    label: &str,
    action: ActionType,
    wait: &sqyre_domain::WaitTilFoundConfig,
) -> Result<()> {
    use sqyre_domain::RepeatMode;
    let needs_timeout = matches!(
        wait.repeat_mode,
        RepeatMode::WaitUntilFound | RepeatMode::WaitWhileFound
    );
    if needs_timeout && wait.timeout().is_none() {
        return Err(ValidateError::Message(format!(
            "{label}: wait modes require a positive timeout (seconds)"
        )));
    }
    check_bounded(
        Bounded::WAIT_INTERVAL,
        action,
        wait.wait_til_found_interval_ms,
    )
}

/// Recursively validate `action` and every descendant via then/else children.
pub fn validate_action_tree(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_tree_with(action, macro_, ActionValidationMode::Complete)
}

/// Like [`validate_action_tree`] using [`validate_action_persist`] at each node.
pub fn validate_action_tree_persist(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_tree_with(action, macro_, ActionValidationMode::Persist)
}

fn validate_action_tree_with(
    action: &Action,
    macro_: Option<&Macro>,
    mode: ActionValidationMode,
) -> Result<()> {
    validate_action_with(action, macro_, mode)?;
    for child in action.children() {
        validate_action_tree_with(child, macro_, mode)?;
    }
    if let Some(else_kids) = action.else_children() {
        for child in else_kids {
            validate_action_tree_with(child, macro_, mode)?;
        }
    }
    Ok(())
}

/// Validate a macro's name and full action tree (for load / pre-run gates).
pub fn validate_macro(macro_: &Macro) -> Result<()> {
    validate_name(EntityKind::Macro, &macro_.name)
        .map_err(|e| ValidateError::Message(format!("macro name {:?}: {e}", macro_.name)))?;
    validate_action_tree(&macro_.root, Some(macro_))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_name_appends_the_first_free_counter() {
        assert_eq!(unique_name("Item", |_| false), "Item");
        assert_eq!(unique_name("Item", |n| n == "Item"), "Item 2");
        assert_eq!(
            unique_name("Item", |n| n == "Item" || n == "Item 2"),
            "Item 3"
        );
    }

    #[test]
    fn reserved_names_are_refused_for_their_kind_only() {
        use sqyre_domain::{ProgramEntityKind, QUICK_ACCESS_HUB_NAME, TEMPORARY_PROGRAM};
        let reserved = |kind, name| {
            matches!(
                validate_name(kind, name),
                Err(ValidateError::Reserved { .. })
            )
        };
        assert!(reserved(EntityKind::Macro, QUICK_ACCESS_HUB_NAME));
        assert!(reserved(EntityKind::Program, TEMPORARY_PROGRAM));
        assert!(validate_name(EntityKind::Macro, TEMPORARY_PROGRAM).is_ok());
        assert!(validate_name(EntityKind::Program, QUICK_ACCESS_HUB_NAME).is_ok());
        let button = EntityKind::Of(ProgramEntityKind::OverlayButton);
        assert!(validate_name(button, QUICK_ACCESS_HUB_NAME).is_ok());
    }

    #[test]
    fn every_kind_checks_names_by_its_rule() {
        for kind in EntityKind::ALL {
            assert!(validate_name(kind, "Farm").is_ok(), "{kind}");
            assert!(validate_name(kind, "").is_err(), "{kind}");
            let file_name = validate_name(kind, "bad~name").is_err();
            assert_eq!(
                file_name,
                kind.spec().name_rule == NameRule::FileName,
                "{kind}"
            );
        }
    }

    use sqyre_domain::test_support::blank_with;

    /// Every bounded field accepts its min and max and rejects one step past
    /// either end with `OutOfRange` — even for Persist, so bad values never save.
    #[test]
    fn bounded_fields_accept_their_range_and_reject_outside_it() {
        type Set = fn(&mut ActionKind, f64);
        let cases: &[(ActionType, Bounded, f64, Set)] = &[
            (ActionType::ImageSearch, Bounded::BLUR, 1.0, |k, v| {
                if let ActionKind::ImageSearch(d) = k {
                    d.blur = v as i32
                }
            }),
            (
                ActionType::ImageSearch,
                Bounded::MATCH_SCALE_PERCENT,
                1.0,
                |k, v| {
                    if let ActionKind::ImageSearch(d) = k {
                        d.match_scale_percent = v as i32
                    }
                },
            ),
            (
                ActionType::ImageSearch,
                Bounded::MATCH_TOLERANCE,
                0.01,
                |k, v| {
                    if let ActionKind::ImageSearch(d) = k {
                        d.tolerance = v
                    }
                },
            ),
            (
                ActionType::ImageSearch,
                Bounded::WAIT_INTERVAL,
                1.0,
                |k, v| {
                    if let ActionKind::ImageSearch(d) = k {
                        d.detection.wait.wait_til_found_interval_ms = v as i32
                    }
                },
            ),
            (ActionType::Ocr, Bounded::BLUR, 1.0, |k, v| {
                if let ActionKind::Ocr(d) = k {
                    d.blur = v as i32
                }
            }),
            (ActionType::Ocr, Bounded::OCR_THRESHOLD, 1.0, |k, v| {
                if let ActionKind::Ocr(d) = k {
                    d.min_threshold = v as i32
                }
            }),
            (ActionType::Ocr, Bounded::OCR_RESIZE, 0.001, |k, v| {
                if let ActionKind::Ocr(d) = k {
                    d.resize = v
                }
            }),
            (
                ActionType::FindPixel,
                Bounded::COLOR_TOLERANCE,
                1.0,
                |k, v| {
                    if let ActionKind::FindPixel(d) = k {
                        d.color_tolerance = v as i32
                    }
                },
            ),
            (ActionType::Type, Bounded::TYPE_DELAY, 1.0, |k, v| {
                if let ActionKind::Type { delay_ms, .. } = k {
                    *delay_ms = v as i32
                }
            }),
            (ActionType::Move, Bounded::SMOOTH_DELAY, 1.0, |k, v| {
                if let ActionKind::Move {
                    point,
                    smooth_delay_ms,
                    ..
                } = k
                {
                    *point = CoordinateRef("100,200".into());
                    *smooth_delay_ms = v as i32;
                }
            }),
        ];
        for &(t, field, step, set) in cases {
            for ok in [field.min, field.max] {
                let a = blank_with(t, |k| set(k, ok));
                assert!(
                    validate_action_persist(&a, None).is_ok(),
                    "{t:?} {field:?} = {ok}"
                );
            }
            for bad in [field.min - step, field.max + step] {
                let a = blank_with(t, |k| set(k, bad));
                assert_eq!(
                    validate_action_persist(&a, None),
                    Err(ValidateError::OutOfRange { action: t, field }),
                    "{t:?} {field:?} = {bad}"
                );
            }
        }
    }

    #[test]
    fn out_of_range_names_action_field_and_bounds() {
        let e = ValidateError::OutOfRange {
            action: ActionType::Ocr,
            field: Bounded::OCR_RESIZE,
        };
        assert_eq!(e.to_string(), "ocr: resize must be between 0.01 and 10");
    }
    use sqyre_domain::{
        CoordinateRef, PressState, ScalarValue, VariableAssignment, VariableDecl, VariableType,
    };

    /// Detection branch whose wait config is an all-zero WaitUntilFound (invalid).
    fn bad_wait_detection() -> sqyre_domain::DetectionBranch {
        sqyre_domain::DetectionBranch {
            wait: sqyre_domain::WaitTilFoundConfig {
                repeat_mode: sqyre_domain::RepeatMode::WaitUntilFound,
                wait_til_found_seconds: 0.0,
                wait_til_found_interval_ms: 0,
                max_iterations: 0,
            },
            ..Default::default()
        }
    }

    #[test]
    fn parse_int_helpers_reject_empty_and_bad_input() {
        assert_eq!(
            parse_positive_i32("").unwrap_err().to_string(),
            "must be a positive integer"
        );
        assert!(parse_positive_i32("abc").is_err());
        assert!(parse_positive_i32("0").is_err());
        assert!(parse_positive_i32("-3").is_err());
        assert_eq!(parse_positive_i32(" 4 ").unwrap(), 4);
        assert_eq!(
            parse_non_negative_i32("").unwrap_err().to_string(),
            "must be a non-negative integer"
        );
        assert!(parse_non_negative_i32("x").is_err());
        assert!(parse_non_negative_i32("-1").is_err());
        assert_eq!(parse_non_negative_i32("0").unwrap(), 0);
    }

    #[test]
    fn search_area_bounds_skips_non_literal_and_rejects_bad_dims() {
        // Any non-literal coord (empty or {var}) skips the bounds check.
        assert!(validate_search_area_literal_bounds("", "0", "10", "10").is_ok());
        assert!(validate_search_area_literal_bounds("0", "{y}", "10", "10").is_ok());
        assert!(validate_search_area_literal_bounds("0", "0", "", "10").is_ok());
        assert!(validate_search_area_literal_bounds("0", "0", "10", " ").is_ok());
        // Float literals coerce to i32.
        assert!(validate_search_area_literal_bounds("0.0", "0.0", "10.9", "10.9").is_ok());
        // Zero-size dims rejected.
        assert!(validate_search_area_literal_bounds("5", "5", "5", "10").is_err());
        // Swapped corners normalize before measuring.
        assert!(validate_search_area_literal_bounds("10", "10", "0", "0").is_ok());
        // Absurdly large dims rejected.
        let err = validate_search_area_literal_bounds("0", "0", "70000", "10")
            .unwrap_err()
            .to_string();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn variable_name_rejects_control_chars() {
        assert!(validate_variable_name("tab\tname").is_err());
        assert!(validate_variable_name("new\nline").is_err());
    }

    #[test]
    fn looks_like_expression_cases() {
        assert!(!looks_like_expression(""));
        assert!(!looks_like_expression("plain_name"));
        assert!(looks_like_expression("a + b"));
        assert!(looks_like_expression("{x}"));
        assert!(looks_like_expression("100%"));
    }

    #[test]
    fn unknown_variable_warning_lists_all() {
        let mut m = Macro::new("t", 0, vec![]);
        m.upsert_variable(VariableDecl {
            name: "known".into(),
            type_: VariableType::Number,
            initial_value: "1".into(),
            ..Default::default()
        });
        // No macro / empty text → no warning.
        assert!(unknown_variable_warning("{x}", None).is_empty());
        assert!(unknown_variable_warning("  ", Some(&m)).is_empty());
        // Known vars and empty-name refs produce no warning.
        assert!(unknown_variable_warning("{known}", Some(&m)).is_empty());
        let w = unknown_variable_warning("{b} {a} {a}", Some(&m));
        assert!(
            w.contains("unknown variables") && w.contains("a") && w.contains("b"),
            "{w}"
        );
    }

    #[test]
    fn entity_name_validation_table() {
        for name in [
            "Demo",
            "Item Name",
            "Item-v2",
            // Windows device-name exceptions stay valid.
            "console",
            "Item.v2",
            // `~` is invalid for catalog entity names, but these names are not `~`.
            "Item Name",
            // Windows trims padded names; reject raw string, keep unpadded valid.
            "Item",
            "Item Name",
        ] {
            assert!(
                validate_entity_name(name).is_ok(),
                "expected valid: {name:?}"
            );
        }

        for name in [
            "",
            ".",
            "..",
            // Path escape / absolute forms.
            "../etc",
            "a/b",
            "a\\b",
            "/abs",
            // Windows drive + NUL + forbidden names.
            "C:foo",
            "has\0nul",
            // Colon mid-name previously slipped past the drive-prefix-only check and
            // produced 0-byte / extensionless ScreenCap files via Windows ADS.
            "Potion:Red",
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "a?b",
            "a*b",
            "ends.",
            "CON",
            "nul.txt",
            "com1",
            "LPT9",
            // `~` joins program~entity keys; a name containing it would misparse
            // at every split_once(PROGRAM_DELIMITER) site and corrupt prefix
            // renames (rename "a" → "c" would rewrite "a~b"'s keys).
            "a~b",
            "~lead",
            "trail~",
            "a~b~c",
            // Windows normalizes "Item " → "Item", so a padded name would pass
            // validation yet alias another entity's file. Reject the raw string.
            "Item ",
            " Item",
            "  ",
            "Item\t",
        ] {
            assert!(
                validate_entity_name(name).is_err(),
                "expected invalid: {name:?}"
            );
        }

        for c in FS_FORBIDDEN_FILENAME_CHARS {
            let name = format!("item{c}name");
            assert!(
                validate_entity_name(&name).is_err(),
                "expected reject for {c:?} in {name:?}"
            );
        }

        assert!(!is_safe_fs_entity_name("a~b"));
    }

    #[test]
    fn variable_name_rejects_braces() {
        assert!(validate_variable_name("{x}").is_err());
        assert!(validate_variable_name("ok").is_ok());
    }

    #[test]
    fn variable_name_rejects_reserved_builtins() {
        assert!(validate_variable_name("StackMax").is_err());
        assert!(validate_variable_name("Row").is_err());
        assert!(validate_variable_name("CellX").is_err());
        assert!(validate_variable_name("CellCount").is_err());
        assert!(validate_variable_name("monitor1Width").is_err());
        assert!(validate_variable_name("Monitor12Height").is_err());
        assert!(validate_variable_name("myStackMax").is_ok());
    }

    #[test]
    fn assignment_rejects_expression() {
        assert!(validate_variable_assignment_name("a+1").is_err());
    }

    #[test]
    fn item_grid_and_search_area_bounds() {
        assert!(validate_item_grid_fields("2", "3", "0").is_ok());
        assert!(validate_item_grid_fields("0", "3", "0").is_err());
        assert!(validate_item_grid_fields("2", "3", "-1").is_err());
        assert!(validate_search_area_literal_bounds("0", "0", "10", "10").is_ok());
        assert!(validate_search_area_literal_bounds("10", "10", "10", "10").is_err());
        assert!(validate_search_area_literal_bounds("{a}", "0", "10", "10").is_ok());
    }

    fn continue_key_wait(keys: &[Key]) -> Action {
        Action::new(ActionKind::continue_key_wait("", keys.to_vec(), false))
    }

    use sqyre_domain::test_support::set_var;

    fn key(key: Key) -> Action {
        sqyre_domain::test_support::key_action(key, PressState::Down)
    }

    #[test]
    fn validate_action_continue_key_wait_requires_continue_key() {
        assert!(validate_action(&continue_key_wait(&[]), None).is_err());
    }

    #[test]
    fn validate_action_tree_walks_children() {
        let root = Action::new(ActionKind::Loop {
            name: "root".into(),
            count: ScalarValue::Int(1),
            subactions: vec![key(Key::A), continue_key_wait(&[])],
        });
        assert!(validate_action(&root, None).is_ok());
        let err = validate_action_tree(&root, None).unwrap_err();
        assert!(err.to_string().contains("continue key"), "{err}");
    }

    #[test]
    fn validate_action_focus_window_previous_needs_no_target() {
        let focus = |previous| {
            Action::new(ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous,
            })
        };
        assert!(validate_action(&focus(false), None).is_err());
        assert!(validate_action(&focus(true), None).is_ok());
    }

    #[test]
    fn validate_action_set_allows_empty_value() {
        assert!(validate_action(
            &set_var("out", sqyre_domain::ScalarValue::String(String::new())),
            None
        )
        .is_ok());
    }

    #[test]
    fn validate_action_set_variable_requires_name() {
        assert!(validate_action(
            &set_var("", sqyre_domain::ScalarValue::String("1".into())),
            None
        )
        .is_err());
    }

    #[test]
    fn validate_action_set_valid_expression() {
        let mut m = Macro::new("test", 0, vec![]);
        m.init_runtime_variables();
        assert!(validate_action(
            &set_var("sum", sqyre_domain::ScalarValue::String("1 + 2".into())),
            Some(&m)
        )
        .is_ok());
    }

    #[test]
    fn validate_action_set_rejects_malformed_expression() {
        let mut m = Macro::new("test", 0, vec![]);
        m.init_runtime_variables();
        let err = validate_action(
            &set_var("sum", sqyre_domain::ScalarValue::String("1 + ".into())),
            Some(&m),
        )
        .unwrap_err();
        assert!(err.to_string().contains("set variable:"), "{err}");
    }

    #[test]
    fn validate_set_variable_value_examples() {
        let mut m = Macro::new("t", 0, vec![]);
        m.variable_decls.push(VariableDecl {
            name: "x".into(),
            type_: VariableType::Number,
            initial_value: "5".into(),
            description: String::new(),
        });
        m.init_runtime_variables();

        assert!(!validate_set_variable_value("hello world", Some(&m)).blocks_submit());
        assert!(!validate_set_variable_value("Mistfall Hunter Item", None).blocks_submit());
        assert!(!validate_set_variable_value("1+{x}", Some(&m)).blocks_submit());
        let missing = validate_set_variable_value("{missing}", Some(&m));
        assert!(!missing.blocks_submit());
        assert!(!missing.warning.is_empty());
        assert!(validate_set_variable_value("1 + ", Some(&m)).blocks_submit());
    }

    #[test]
    fn preview_calculate_examples() {
        use sqyre_domain::{root_loop, Action, ActionKind, VariableAssignment};

        let mut m = Macro::new("t", 0, vec![]);
        m.variable_decls.push(VariableDecl {
            name: "count".into(),
            type_: VariableType::Number,
            initial_value: "5".into(),
            description: String::new(),
        });
        m.variable_decls.push(VariableDecl {
            name: "label".into(),
            type_: VariableType::Text,
            initial_value: String::new(),
            description: String::new(),
        });
        m.root = root_loop(vec![Action::new(ActionKind::SetVariable {
            assignments: vec![VariableAssignment::new(
                "result",
                sqyre_domain::ScalarValue::String("0".into()),
            )],
        })]);
        m.init_runtime_variables();

        assert_eq!(preview_calculate("", &m).unwrap(), "");
        assert_eq!(preview_calculate("2 + 3", &m).unwrap(), "= 5");
        assert_eq!(preview_calculate("{count} * 2", &m).unwrap(), "= 10");
        assert_eq!(
            preview_calculate("{label} + 1", &m).unwrap(),
            "valid (result depends on runtime values)"
        );
        assert_eq!(
            preview_calculate("{result} + 1", &m).unwrap(),
            "valid (result depends on runtime values)"
        );
        assert_eq!(
            preview_calculate("{missing} + 1", &m).unwrap(),
            "valid (result depends on runtime values)"
        );
    }

    #[test]
    fn validate_action_rejects_bad_variable_name() {
        let a = Action::new(ActionKind::SetVariable {
            assignments: vec![VariableAssignment::new(
                "a+b",
                sqyre_domain::ScalarValue::String("1+1".into()),
            )],
        });
        let err = validate_action(&a, None).unwrap_err();
        assert!(err.to_string().contains("variable \"a+b\""), "{err}");
    }

    #[test]
    fn validate_numeric_without_macro_still_checks_structure() {
        assert!(!validate_numeric_expression("100", None).blocks_submit());
        assert!(!validate_numeric_expression("1+2", None).blocks_submit());
        assert!(validate_numeric_expression("1 + ", None).blocks_submit());
        assert!(!validate_numeric_expression("{x}", None).blocks_submit());
    }

    #[test]
    fn validate_variable_references_warns_only() {
        let mut m = Macro::new("t", 0, vec![]);
        m.variable_decls.push(VariableDecl {
            name: "x".into(),
            type_: VariableType::Number,
            initial_value: "5".into(),
            description: String::new(),
        });
        m.init_runtime_variables();
        let ok = validate_variable_references("{x}", Some(&m));
        assert!(!ok.blocks_submit());
        assert!(ok.warning.is_empty());
        let warn = validate_variable_references("{missing}", Some(&m));
        assert!(!warn.blocks_submit());
        assert!(!warn.warning.is_empty());
    }

    #[test]
    fn validate_image_search_requires_target_and_wait_timeout() {
        let empty = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                search_area: Default::default(),
                tolerance: 0.95,
                blur: 5,
                ..Default::default()
            },
        )));
        assert!(validate_action(&empty, None)
            .unwrap_err()
            .to_string()
            .contains("target"));
        // Persist allows saving without items; tree/run still flag via Complete.
        assert!(validate_action_persist(&empty, None).is_ok());

        let tags_only = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                target_tags: vec!["+weapon".into()],
                search_area: CoordinateRef("Game~Box".into()),
                tolerance: 0.95,
                blur: 5,
                ..Default::default()
            },
        )));
        assert!(validate_action(&tags_only, None).is_ok());

        let bad_wait = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                targets: vec!["Game~Item".into()],
                search_area: Default::default(),
                tolerance: 0.95,
                blur: 5,
                detection: bad_wait_detection(),
                ..Default::default()
            },
        )));
        assert!(validate_action(&bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("timeout"));
        assert!(validate_action_persist(&bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("timeout"));

        // Empty targets must not mask a bad wait on persist.
        let empty_bad_wait = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                search_area: Default::default(),
                tolerance: 0.95,
                blur: 5,
                detection: bad_wait_detection(),
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&empty_bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("timeout"));
    }

    #[test]
    fn validate_find_pixel_requires_color() {
        let a = Action::new(ActionKind::FindPixel(Box::new(
            sqyre_domain::FindPixelData {
                ..Default::default()
            },
        )));
        assert!(validate_action(&a, None)
            .unwrap_err()
            .to_string()
            .contains("color"));
    }

    #[test]
    fn validate_navigate_key_requires_chord() {
        let a = Action::new(ActionKind::NavigateKey {
            name: String::new(),
            chord: vec![],
            exit: false,
            subactions: vec![],
        });
        assert!(validate_action(&a, None)
            .unwrap_err()
            .to_string()
            .contains("chord"));
    }

    #[test]
    fn validate_for_each_cell_requires_collection_range() {
        let empty = Action::new(ActionKind::ForEachCell {
            name: String::new(),
            cells: CoordinateRef(String::new()),
            subactions: vec![],
        });
        assert!(validate_action(&empty, None)
            .unwrap_err()
            .to_string()
            .contains("select a search-area cell range"));

        let desktop = Action::new(ActionKind::ForEachCell {
            name: String::new(),
            cells: CoordinateRef("Game~Box".into()),
            subactions: vec![],
        });
        assert!(validate_action(&desktop, None)
            .unwrap_err()
            .to_string()
            .contains("must be a search-area cell range"));

        let ok = Action::new(ActionKind::ForEachCell {
            name: String::new(),
            cells: CoordinateRef::collection("Game", "Grid", 1, 1, 2, 2),
            subactions: vec![],
        });
        assert!(validate_action(&ok, None).is_ok());
    }

    #[test]
    fn validate_move_requires_point() {
        let a = Action::new(ActionKind::Move {
            point: CoordinateRef(String::new()),
            smooth: false,
            smooth_low: 0.05,
            smooth_high: 0.2,
            smooth_delay_ms: 1,
        });
        assert!(validate_action(&a, None)
            .unwrap_err()
            .to_string()
            .contains("point"));
    }

    #[test]
    fn validate_move_accepts_catalog_point_ref() {
        let a = Action::new(ActionKind::Move {
            point: CoordinateRef("General~Windows".into()),
            smooth: false,
            smooth_low: 0.05,
            smooth_high: 0.2,
            smooth_delay_ms: 1,
        });
        assert!(validate_action(&a, None).is_ok());
    }

    #[test]
    fn validate_detection_requires_search_area_on_complete() {
        let image = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                targets: vec!["Game~Item".into()],
                search_area: Default::default(),
                tolerance: 0.95,
                blur: 5,
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&image, None).is_ok());
        assert!(validate_action(&image, None)
            .unwrap_err()
            .to_string()
            .contains("search area"));

        let ocr = Action::new(ActionKind::Ocr(Box::new(sqyre_domain::OcrData {
            target: "ok".into(),
            resize: 1.0,
            ..Default::default()
        })));
        assert!(validate_action_persist(&ocr, None).is_ok());
        assert!(validate_action(&ocr, None)
            .unwrap_err()
            .to_string()
            .contains("search area"));

        let pixel = Action::new(ActionKind::FindPixel(Box::new(
            sqyre_domain::FindPixelData {
                target_color: "ffffff".into(),
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&pixel, None).is_ok());
        assert!(validate_action(&pixel, None)
            .unwrap_err()
            .to_string()
            .contains("search area"));
    }

    #[test]
    fn validate_run_macro_requires_name() {
        let a = Action::new(ActionKind::RunMacro {
            macro_name: String::new(),
        });
        assert!(validate_action(&a, None)
            .unwrap_err()
            .to_string()
            .contains("macro name"));
    }

    #[test]
    fn validate_conditional_requires_clause_operands() {
        let a = Action::new(ActionKind::Conditional {
            condition: sqyre_domain::ConditionBlock {
                name: "c".into(),
                match_mode: sqyre_domain::MatchMode::All,
                clauses: vec![sqyre_domain::ConditionClause {
                    left: ScalarValue::String(String::new()),
                    operator: sqyre_domain::ConditionOperator::Equals,
                    right: ScalarValue::String("x".into()),
                }],
            },
            subactions: vec![],
            else_actions: vec![],
        });
        assert!(validate_action(&a, None)
            .unwrap_err()
            .to_string()
            .contains("left operand"));
    }

    #[test]
    fn validate_conditional_allows_spaced_string_literals() {
        let a = Action::new(ActionKind::Conditional {
            condition: sqyre_domain::ConditionBlock {
                name: "c".into(),
                match_mode: sqyre_domain::MatchMode::All,
                clauses: vec![sqyre_domain::ConditionClause {
                    left: ScalarValue::String("{ItemName}".into()),
                    operator: sqyre_domain::ConditionOperator::Equals,
                    right: ScalarValue::String("Mistfall Hunter Item Top".into()),
                }],
            },
            subactions: vec![],
            else_actions: vec![],
        });
        assert!(validate_action(&a, None).is_ok());
    }
}
