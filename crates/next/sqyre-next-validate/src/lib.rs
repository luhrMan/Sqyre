//! Validation helpers for macro entries and actions.

#![forbid(unsafe_code)]

use sqyre_next_domain::{kind, EntityName};

use sqyre_next_domain::SaveVariable;
use sqyre_next_domain::Wait;
use sqyre_next_domain::{
    collect_known_variable_names, evaluate_expression, Action, ActionKind, ActionType, AreaTarget,
    Bounded, ColorSource, CoordRef, Count, EntityKind, FieldRef, FieldSpec, ItemRef, Macro, Move,
    NameKey, NameRule, ProgramEntityKind, ResolveError, ScalarValue, VariableStore, Visit,
    WaitMode,
};
use sqyre_next_domain::{ForEachCell, ForEachRow};
use thiserror::Error;

mod runnable;
pub use runnable::RunnableMacro;

#[derive(Debug, Error, PartialEq)]
pub enum ValidateError {
    #[error("name cannot be empty")]
    EmptyName,
    /// The name is one Sqyre gives an entity of this kind itself.
    #[error("“{name}” is reserved for {}", reserved.held_by)]
    Reserved {
        name: String,
        reserved: &'static sqyre_next_domain::ReservedName,
    },
    /// A fixed message; text that varies is a variant of its own.
    #[error("{0}")]
    Message(&'static str),
    #[error(
        "name cannot contain forbidden file character {c:?} (disallowed: < > : \" / \\ | ? * and controls)"
    )]
    ForbiddenChar { c: char },
    #[error("name {name:?} is a reserved Windows device name")]
    WindowsDevice { name: String },
    #[error(
        "name cannot contain {:?} (catalog key delimiter)",
        sqyre_next_domain::PROGRAM_DELIMITER
    )]
    KeyDelimiter,
    /// An entity's name breaks its kind's rule.
    #[error("{kind} name {name:?}: {source}")]
    InvalidName {
        kind: EntityKind,
        name: String,
        source: Box<ValidateError>,
    },
    #[error("invalid variable: {0}")]
    InvalidVariable(&'static str),
    #[error("invalid variable: {name:?} is a reserved runtime builtin name")]
    ReservedVariable { name: String },
    /// A declared Number variable's starting value is not a number
    /// (owner, 2026-12-13): the macro loads and saves, its row shows
    /// the problem, and it does not run until the value is fixed.
    #[error("variable {} is a Number but its starting value is not a number", name.as_str())]
    NumberVariableStart { name: EntityName<kind::Variable> },
    /// Variable-reference / scalar-coercion failure while validating.
    #[error(transparent)]
    Resolve(#[from] sqyre_next_domain::ResolveError),
    /// `sqyre_next_domain::KeyError` (failsafe chord / continue-key rules).
    #[error(transparent)]
    Key(#[from] sqyre_next_domain::KeyError),
    /// A bounded number lies outside its [`sqyre_next_domain`] range.
    #[error("{}: {} must be between {} and {}", action.label(), field.label, range.min, range.max)]
    OutOfRange {
        action: ActionType,
        field: &'static FieldSpec,
        range: Bounded,
    },
    /// An action sits under a parent that cannot hold it.
    #[error("{} cannot go under {}", child.label(), parent.label())]
    Placement {
        child: ActionType,
        parent: ActionType,
    },
    /// A macro playback delay lies outside its allowed range.
    #[error("{field}: must be between {} and {}", range.min, range.max)]
    MacroDelayOutOfRange { field: &'static str, range: Bounded },
    #[error("invalid search area (width={width} height={height}); need positive dimensions")]
    EmptySearchArea { width: i32, height: i32 },
    #[error("search area dimensions too large ({width}x{height})")]
    SearchAreaTooLarge { width: i32, height: i32 },
    /// A problem in one action's fields.
    #[error("{}: {problem}", action.label())]
    Action {
        action: ActionType,
        #[source]
        problem: ActionProblem,
    },
}

/// What is wrong with one action's fields.
#[derive(Debug, Error, PartialEq)]
pub enum ActionProblem {
    /// A needed field is empty; `verb` says what to do with it (set, add,
    /// record).
    #[error("{verb} {at}")]
    Missing { verb: &'static str, at: FieldAt },
    #[error("{at}: {source}")]
    Field {
        at: FieldAt,
        source: Box<ValidateError>,
    },
    #[error(
        "{at}: {text:?} is not a {} reference (Program~Name, or one {{variable}})",
        EntityKind::Of(*kind)
    )]
    NotAReference {
        at: FieldAt,
        text: String,
        kind: ProgramEntityKind,
    },
    #[error(
        "{at}: {text:?} is not an item reference (Program~Item, Program~Item~Variant, or one {{variable}})"
    )]
    NotAnItem { at: FieldAt, text: String },
    #[error("{at}: {text:?} is not a count (a whole number from 0, or an expression)")]
    NotACount { at: FieldAt, text: String },
    #[error("{at}: {text:?} is not a colour (#RRGGBB, or one {{variable}})")]
    NotAColour { at: FieldAt, text: String },
    /// A variable the action writes has a name it cannot have.
    #[error("{at} {name:?}: {source}")]
    OutputName {
        at: FieldAt,
        name: String,
        source: Box<ValidateError>,
    },
    #[error("add at least one target item or include (+ ) tag")]
    NoTargets,
    #[error("add at least one source column")]
    NoSources,
    #[error("cells must be a search-area cell range (not a whole search area)")]
    WholeArea,
    /// The variable Save Variable writes has a name it cannot have.
    #[error(transparent)]
    SaveName(Box<ValidateError>),
}

/// Where a field is: on its own, in a numbered row of a rows field, or in a
/// nested field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldAt {
    pub field: &'static FieldSpec,
    pub outer: Option<(&'static FieldSpec, Option<usize>)>,
}

impl std::fmt::Display for FieldAt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = self.field.label;
        match self.outer {
            None => f.write_str(label),
            Some((rows, Some(n))) => write!(f, "{label} in {} {n}", rows.label),
            Some((nested, None)) => write!(f, "{label} in {}", nested.label),
        }
    }
}

/// The variables a text names that its macro does not know, sorted, each
/// once.
#[derive(Debug, Clone, PartialEq)]
pub struct UnknownVariables(Vec<String>);

impl std::fmt::Display for UnknownVariables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0.as_slice() {
            [one] => write!(f, "unknown variable {one:?}"),
            many => write!(f, "unknown variables: {}", many.join(", ")),
        }
    }
}

pub type Result<T> = std::result::Result<T, ValidateError>;

/// The result of checking one entry or field.
#[derive(Debug, PartialEq)]
pub enum EntryCheck {
    Ok,
    Warn(UnknownVariables),
    Error(ValidateError),
}

impl EntryCheck {
    pub fn blocks_submit(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

impl From<Result<()>> for EntryCheck {
    fn from(result: Result<()>) -> Self {
        match result {
            Ok(()) => Self::Ok,
            Err(error) => Self::Error(error),
        }
    }
}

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
            "name cannot start or end with whitespace",
        ));
    }
    if name.is_empty() {
        return Err(ValidateError::EmptyName);
    }
    if name == "." || name == ".." {
        return Err(ValidateError::Message("name cannot be \".\" or \"..\""));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(ValidateError::Message("name cannot be an absolute path"));
    }
    if let Some(c) = name
        .chars()
        .find(|c| *c == '\0' || c.is_control() || FS_FORBIDDEN_FILENAME_CHARS.contains(c))
    {
        return Err(ValidateError::ForbiddenChar { c });
    }
    // Windows strips / rejects trailing periods in file names.
    if name.ends_with('.') {
        return Err(ValidateError::Message("name cannot end with a period"));
    }
    if is_windows_reserved_device_name(name) {
        return Err(ValidateError::WindowsDevice { name: name.into() });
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
        NameRule::Variable => validate_variable_name(name)?,
        NameRule::Optional => {}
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
    if name.contains(sqyre_next_domain::PROGRAM_DELIMITER) {
        return Err(ValidateError::KeyDelimiter);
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
        return Err(ValidateError::EmptySearchArea {
            width: w,
            height: h,
        });
    }
    if w > 1 << 16 || h > 1 << 16 {
        return Err(ValidateError::SearchAreaTooLarge {
            width: w,
            height: h,
        });
    }
    Ok(())
}

fn parse_coord_literal(s: &str) -> Option<i32> {
    let s = s.trim();
    if s.is_empty() || sqyre_next_domain::varref::contains(s) {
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
            "must not contain $, {, or }",
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(ValidateError::InvalidVariable(
            "must not contain control characters",
        ));
    }
    if sqyre_next_domain::is_reserved_runtime_variable_name(&EntityName::<kind::Variable>::new(
        name,
    )) {
        return Err(ValidateError::ReservedVariable { name: name.into() });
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
    t.contains(['+', '-', '*', '/', '(', ')', '%']) || sqyre_next_domain::varref::contains(t)
}

pub fn validate_variable_assignment_name(name: &str) -> Result<()> {
    validate_variable_name(name)?;
    if looks_like_expression(name) {
        return Err(ValidateError::InvalidVariable(
            "must be a simple variable name, not an expression",
        ));
    }
    Ok(())
}

/// The variables `text` names that `macro_` does not know; `None` when
/// there are none or there is no macro to know them.
pub fn unknown_variables(text: &str, macro_: Option<&Macro>) -> Option<UnknownVariables> {
    let macro_ = macro_?;
    if text.trim().is_empty() {
        return None;
    }
    let known = collect_known_variable_names(macro_);
    let mut unknown: Vec<String> = Vec::new();
    for name in sqyre_next_domain::varref::names(text) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if !sqyre_next_domain::is_known_variable(&known, &NameKey::of(name)) {
            unknown.push(name.to_string());
        }
    }
    unknown.sort();
    unknown.dedup();
    (!unknown.is_empty()).then_some(UnknownVariables(unknown))
}

/// [`EntryCheck::Ok`], or a warning naming `text`'s unknown variables.
fn warn_unknown(text: &str, macro_: Option<&Macro>) -> EntryCheck {
    match unknown_variables(text, macro_) {
        Some(unknown) => EntryCheck::Warn(unknown),
        None => EntryCheck::Ok,
    }
}

/// Whether text will be evaluated as arithmetic at runtime (re-exported from domain).
pub use sqyre_next_domain::looks_like_arithmetic;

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
    for name in sqyre_next_domain::varref::names(expr) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if vars.get(&NameKey::of(name)).is_none() {
            vars.set(name, ScalarValue::Int(0));
        }
    }
    evaluate_expression(expr, &vars)?;
    Ok(())
}

/// Runtime variables for `macro_`, falling back to declared initial values for any
/// decl not yet present in its live store (e.g. never-initialized macros).
fn scratch_variables(macro_: &Macro) -> VariableStore {
    let mut vars = macro_.initial_variables();
    for (name, val) in macro_.variables.iter() {
        vars.set(name.clone(), val.clone());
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
    for name in sqyre_next_domain::varref::names(expr) {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if vars.get(&NameKey::of(name)).is_none() {
            vars.set(name, ScalarValue::Int(0));
            runtime_dependent = true;
        }
    }

    let res = evaluate_expression(expr, &vars)?;
    if runtime_dependent || unknown_variables(expr, Some(macro_)).is_some() {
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
pub fn validate_set_variable_value(text: &str, macro_: Option<&Macro>) -> EntryCheck {
    if text.trim().is_empty() {
        return EntryCheck::Ok;
    }
    if looks_like_arithmetic(text) {
        if let Err(e) = validate_expression_structure(text, macro_) {
            return EntryCheck::Error(e);
        }
    }
    warn_unknown(text, macro_)
}

/// Warning-only check for `{variable}` references.
pub fn validate_variable_references(text: &str, macro_: Option<&Macro>) -> EntryCheck {
    warn_unknown(text, macro_)
}

/// Numeric field: empty, literal number, or valid arithmetic.
pub fn validate_numeric_expression(text: &str, macro_: Option<&Macro>) -> EntryCheck {
    if text.trim().is_empty() {
        return EntryCheck::Ok;
    }
    if let Err(e) = validate_expression_structure(text, macro_) {
        return EntryCheck::Error(e);
    }
    warn_unknown(text, macro_)
}

/// One step from an action to a field a warning sits on, in the
/// shape of the walk's path to that field: a field's key, or a
/// row's index inside its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningSeg {
    Field(&'static str),
    Row(usize),
}

/// A reference to a variable `macro_` does not know, on one field
/// of one action (`fields.md`: shown on the field, never blocking
/// a save).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldWarning {
    pub path: Vec<WarningSeg>,
    pub unknown: UnknownVariables,
}

/// Every field of `action` whose text references a variable
/// `macro_` does not know, in field order, with the walk path to
/// each. Subactions are actions of their own: the caller walks
/// them separately. Structural errors are not warnings and are
/// not reported here; `validate_action` owns those.
pub fn action_unknown_variable_warnings(action: &Action, macro_: &Macro) -> Vec<FieldWarning> {
    let mut out = Vec::new();
    collect_field_warnings(&action.kind, macro_, &mut Vec::new(), &mut out);
    out
}

fn collect_field_warnings(
    fields: &dyn Visit,
    macro_: &Macro,
    path: &mut Vec<WarningSeg>,
    out: &mut Vec<FieldWarning>,
) {
    fn warn(
        check: EntryCheck,
        key: &'static str,
        path: &[WarningSeg],
        out: &mut Vec<FieldWarning>,
    ) {
        if let EntryCheck::Warn(unknown) = check {
            let mut full = path.to_vec();
            full.push(WarningSeg::Field(key));
            out.push(FieldWarning {
                path: full,
                unknown,
            });
        }
    }
    fn warn_var(
        name: &EntityName<kind::Variable>,
        key: &'static str,
        macro_: &Macro,
        path: &[WarningSeg],
        out: &mut Vec<FieldWarning>,
    ) {
        warn(
            validate_variable_references(&format!("{{{}}}", name.as_str()), Some(macro_)),
            key,
            path,
            out,
        );
    }
    fields.visit(&mut |spec, value| {
        if fields.ignores(spec) {
            return;
        }
        match value {
            FieldRef::Text(text) => warn(
                validate_variable_references(text, Some(macro_)),
                spec.key,
                path,
                out,
            ),
            FieldRef::Value(ScalarValue::String(text)) => warn(
                validate_set_variable_value(text, Some(macro_)),
                spec.key,
                path,
                out,
            ),
            FieldRef::NumberExpr(ScalarValue::String(text)) => warn(
                validate_numeric_expression(text, Some(macro_)),
                spec.key,
                path,
                out,
            ),
            FieldRef::Count(Some(Count::Expr(text))) => warn(
                validate_numeric_expression(text, Some(macro_)),
                spec.key,
                path,
                out,
            ),
            FieldRef::Point(CoordRef::Var(name)) => {
                warn_var(name, spec.key, macro_, path, out);
            }
            FieldRef::Area(CoordRef::Var(name)) => {
                warn_var(name, spec.key, macro_, path, out);
            }
            FieldRef::ItemRefs(items) => {
                for item in items {
                    if let ItemRef::Var(name) = item {
                        warn_var(name, spec.key, macro_, path, out);
                    }
                }
            }
            FieldRef::Rows(rows) => {
                path.push(WarningSeg::Field(spec.key));
                for i in 0..rows.len() {
                    path.push(WarningSeg::Row(i));
                    collect_field_warnings(rows.row(i), macro_, path, out);
                    path.pop();
                }
                path.pop();
            }
            FieldRef::Keyed(rows) => {
                path.push(WarningSeg::Field(spec.key));
                for i in 0..rows.len() {
                    path.push(WarningSeg::Row(i));
                    collect_field_warnings(rows.row(i), macro_, path, out);
                    path.pop();
                }
                path.pop();
            }
            FieldRef::Nested(inner) => {
                path.push(WarningSeg::Field(spec.key));
                collect_field_warnings(inner, macro_, path, out);
                path.pop();
            }
            FieldRef::Toggle(Some(inner)) => {
                path.push(WarningSeg::Field(spec.key));
                collect_field_warnings(inner, macro_, path, out);
                path.pop();
            }
            FieldRef::Bounded(..)
            | FieldRef::Value(_)
            | FieldRef::NumberExpr(_)
            | FieldRef::Point(_)
            | FieldRef::Area(_)
            | FieldRef::Color(_)
            | FieldRef::Count(_)
            | FieldRef::Name(_)
            | FieldRef::Ref(..)
            | FieldRef::Output(..)
            | FieldRef::Bool(_)
            | FieldRef::OptionalBool(_)
            | FieldRef::Number(_)
            | FieldRef::Positive(_)
            | FieldRef::OptionalPositive(_)
            | FieldRef::Tags(_)
            | FieldRef::TagFilters(_)
            | FieldRef::Enum(_)
            | FieldRef::Key(_)
            | FieldRef::OptionalKey(_)
            | FieldRef::Keys(_)
            | FieldRef::FixedColor(_)
            | FieldRef::OneOf(_)
            | FieldRef::Toggle(None)
            | FieldRef::Action(_)
            | FieldRef::Actions(_) => {}
        }
    });
}

fn yaml_string_value(v: &ScalarValue) -> Option<&str> {
    match v {
        ScalarValue::String(s) => Some(s.as_str()),
        _ => None,
    }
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
    let check = FieldCheck {
        action: action.action_type(),
        macro_,
        mode,
    };
    // A value out of range is reported before anything else.
    let (mut out_of_range, mut first) = (None, None);
    action.kind.visit(&mut |spec, value| {
        if action.kind.ignores(spec) {
            return;
        }
        match check.field(spec, value, None) {
            Err(e @ ValidateError::OutOfRange { .. }) => {
                out_of_range.get_or_insert(e);
            }
            Err(e) => {
                first.get_or_insert(e);
            }
            Ok(()) => {}
        }
    });
    match out_of_range.or(first) {
        Some(e) => Err(e),
        None => check.cross_field(&action.kind),
    }
}

/// Checks one action's fields by their spec.
struct FieldCheck<'m> {
    action: ActionType,
    macro_: Option<&'m Macro>,
    mode: ActionValidationMode,
}

impl FieldCheck<'_> {
    fn problem(&self, problem: ActionProblem) -> ValidateError {
        ValidateError::Action {
            action: self.action,
            problem,
        }
    }

    /// `error` in the field at `at`, unless it is only a warning.
    fn in_field(&self, at: FieldAt, check: EntryCheck) -> Result<()> {
        match check {
            EntryCheck::Error(error) => Err(self.problem(ActionProblem::Field {
                at,
                source: Box::new(error),
            })),
            EntryCheck::Ok | EntryCheck::Warn(_) => Ok(()),
        }
    }

    /// `spec`'s value, inside the `outer` field when it is set: in its row
    /// `n` for rows, in the mapping itself for a nested one.
    fn field(
        &self,
        spec: &'static FieldSpec,
        value: FieldRef<'_>,
        outer: Option<(&'static FieldSpec, Option<usize>)>,
    ) -> Result<()> {
        let at = FieldAt { field: spec, outer };
        if spec.needed && is_empty(value) {
            let reference = matches!(
                value,
                FieldRef::Ref(..) | FieldRef::Point(_) | FieldRef::Area(_) | FieldRef::ItemRefs(_)
            );
            if !reference || self.mode == ActionValidationMode::Complete {
                let verb = match value {
                    FieldRef::Key(_) | FieldRef::OptionalKey(_) | FieldRef::Keys(_) => "record",
                    FieldRef::Rows(_)
                    | FieldRef::Keyed(_)
                    | FieldRef::ItemRefs(_)
                    | FieldRef::Tags(_)
                    | FieldRef::TagFilters(_)
                    | FieldRef::Actions(_) => "add",
                    _ => "set",
                };
                return Err(self.problem(ActionProblem::Missing { verb, at }));
            }
        }
        let malformed_coord = |text: &String, kind| {
            Err(self.problem(ActionProblem::NotAReference {
                at,
                text: text.clone(),
                kind,
            }))
        };
        let each = |fields: &dyn Visit, outer| {
            let mut first = Ok(());
            fields.visit(&mut |s, v| {
                if first.is_ok() && !fields.ignores(s) {
                    first = self.field(s, v, outer);
                }
            });
            first
        };
        match value {
            FieldRef::Bounded(number, range) => match number.get() {
                Some(n) => self.bounded(spec, range, n),
                None => Ok(()),
            },
            FieldRef::NumberExpr(ScalarValue::String(text)) => {
                self.in_field(at, validate_numeric_expression(text, self.macro_))
            }
            FieldRef::Value(v) => match yaml_string_value(v) {
                Some(text) if looks_like_arithmetic(text) => {
                    self.in_field(at, validate_expression_structure(text, self.macro_).into())
                }
                _ => Ok(()),
            },
            FieldRef::Point(CoordRef::Malformed(text)) => {
                malformed_coord(text, ProgramEntityKind::Point)
            }
            FieldRef::Area(CoordRef::Malformed(text)) => {
                malformed_coord(text, ProgramEntityKind::SearchArea)
            }
            FieldRef::ItemRefs(targets) => match targets.iter().find_map(|t| match t {
                ItemRef::Malformed(text) => Some(text),
                ItemRef::Item(_) | ItemRef::Var(_) => None,
            }) {
                Some(text) => Err(self.problem(ActionProblem::NotAnItem {
                    at,
                    text: text.clone(),
                })),
                None => Ok(()),
            },
            FieldRef::Count(Some(sqyre_next_domain::Count::Expr(text))) => {
                self.in_field(at, validate_numeric_expression(text, self.macro_))
            }
            FieldRef::Count(Some(sqyre_next_domain::Count::Malformed(text))) => {
                Err(self.problem(ActionProblem::NotACount {
                    at,
                    text: text.clone(),
                }))
            }
            FieldRef::Color(ColorSource::Malformed(text)) => {
                Err(self.problem(ActionProblem::NotAColour {
                    at,
                    text: text.clone(),
                }))
            }
            FieldRef::Output(name, _) if !name.trim().is_empty() => {
                validate_variable_assignment_name(name).map_err(|e| {
                    self.problem(ActionProblem::OutputName {
                        at,
                        name: name.to_string(),
                        source: Box::new(e),
                    })
                })
            }
            FieldRef::Rows(rows) => {
                for i in 0..rows.len() {
                    each(rows.row(i), Some((spec, Some(i + 1))))?;
                }
                Ok(())
            }
            FieldRef::Toggle(Some(fields)) => each(fields, None),
            FieldRef::Nested(fields) => each(fields, Some((spec, None))),
            // Nothing to check beyond being set: the type holds only good
            // values, or the field is checked where it is used.
            FieldRef::Text(_)
            | FieldRef::Name(_)
            | FieldRef::Ref(..)
            | FieldRef::Output(..)
            | FieldRef::Bool(_)
            | FieldRef::OptionalBool(_)
            | FieldRef::Number(_)
            | FieldRef::Positive(_)
            | FieldRef::OptionalPositive(_)
            | FieldRef::NumberExpr(_)
            | FieldRef::Point(_)
            | FieldRef::Area(_)
            | FieldRef::Color(_)
            | FieldRef::Count(_)
            | FieldRef::Tags(_)
            | FieldRef::TagFilters(_)
            | FieldRef::Enum(_)
            | FieldRef::Key(_)
            | FieldRef::OptionalKey(_)
            | FieldRef::Keys(_)
            | FieldRef::FixedColor(_)
            | FieldRef::OneOf(_)
            | FieldRef::Keyed(_)
            | FieldRef::Toggle(None)
            | FieldRef::Action(_)
            | FieldRef::Actions(_) => Ok(()),
        }
    }

    fn bounded(&self, field: &'static FieldSpec, range: Bounded, value: f64) -> Result<()> {
        if range.contains(value) {
            Ok(())
        } else {
            Err(ValidateError::OutOfRange {
                action: self.action,
                field,
                range,
            })
        }
    }

    /// Rules that read more than one field.
    fn cross_field(&self, kind: &ActionKind) -> Result<()> {
        let complete = self.mode == ActionValidationMode::Complete;
        match kind {
            ActionKind::ImageSearch(d) if complete => {
                let has_targets = !d.targets.is_empty();
                let has_include_tag = d
                    .target_tags
                    .iter()
                    .any(|t| t.is_include() && !t.is_blank());
                if !has_targets && !has_include_tag {
                    return Err(self.problem(ActionProblem::NoTargets));
                }
            }
            ActionKind::ForEachRow(ForEachRow { sources, .. }) => {
                if sources.iter().all(|s| s.source.trim().is_empty()) {
                    return Err(self.problem(ActionProblem::NoSources));
                }
            }
            ActionKind::ForEachCell(ForEachCell {
                cells: CoordRef::Entity(AreaTarget { cells: None, .. }),
                ..
            }) if complete => {
                return Err(self.problem(ActionProblem::WholeArea));
            }
            ActionKind::Wait(Wait {
                mode: WaitMode::ContinueKey,
                continue_key,
                ..
            }) => sqyre_next_domain::validate_continue_key(continue_key)?,
            ActionKind::SaveVariable(SaveVariable { variable_name, .. }) => {
                validate_variable_assignment_name(variable_name.as_str())
                    .map_err(|e| self.problem(ActionProblem::SaveName(Box::new(e))))?;
            }
            // Smooth low must not pass smooth high, on the low field
            // in the must-be-between form (decision 4). Only while
            // Smooth is on: off, both fields are ignored (I21) and
            // their own ranges are not even checked. Reaching here
            // means both values are inside their [0, 1] ranges, so
            // the order range [0, high] is always well-formed.
            ActionKind::Move(m) if m.smooth && m.smooth_low > m.smooth_high => {
                return Err(ValidateError::OutOfRange {
                    action: self.action,
                    field: Move::SMOOTH_LOW.spec(),
                    range: Bounded::new("smooth low", Bounded::SMOOTH_LOW.min, m.smooth_high),
                });
            }
            _ => {}
        }
        Ok(())
    }
}

/// The value holds nothing: no text, no reference, no entries.
fn is_empty(value: FieldRef<'_>) -> bool {
    match value {
        FieldRef::Text(s) | FieldRef::Name(s) | FieldRef::Ref(s, _) | FieldRef::Output(s, _) => {
            s.trim().is_empty()
        }
        FieldRef::Value(v) | FieldRef::NumberExpr(v) => v.as_display().trim().is_empty(),
        FieldRef::Point(c) => c.is_unset(),
        FieldRef::Area(c) => c.is_unset(),
        FieldRef::Color(c) => c.is_unset(),
        FieldRef::Count(c) => c.is_none(),
        FieldRef::ItemRefs(v) => v.is_empty(),
        FieldRef::Tags(v) => v.is_empty(),
        FieldRef::TagFilters(v) => v.is_empty(),
        FieldRef::OptionalKey(k) => k.is_none(),
        FieldRef::Keys(k) => k.is_empty(),
        FieldRef::Rows(rows) => rows.is_empty(),
        FieldRef::Actions(a) => a.is_empty(),
        FieldRef::Number(n) | FieldRef::Bounded(n, _) => n.get().is_none(),
        FieldRef::Bool(_)
        | FieldRef::Enum(_)
        | FieldRef::Nested(_)
        | FieldRef::Positive(_)
        | FieldRef::Key(_)
        | FieldRef::Action(_) => false,
        FieldRef::Toggle(fields) => fields.is_none(),
        FieldRef::OptionalBool(b) => b.is_none(),
        FieldRef::OneOf(chosen) => is_empty(chosen.chosen().1),
        FieldRef::Keyed(rows) => rows.is_empty(),
        FieldRef::FixedColor(c) => c.is_none(),
        FieldRef::OptionalPositive(n) => n.is_none(),
    }
}

/// Recursively validate `action` and every descendant via then/else children.
pub fn validate_action_tree(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_tree_with(action, macro_, ActionValidationMode::Complete)
}

/// Like [`validate_action_tree`] using [`validate_action_persist`] at each node.
pub fn validate_action_tree_persist(action: &Action, macro_: Option<&Macro>) -> Result<()> {
    validate_action_tree_with(action, macro_, ActionValidationMode::Persist)
}

fn check_child_placement(parent: ActionType, child: ActionType) -> Result<()> {
    if sqyre_next_domain::placement_allows(parent, child) {
        Ok(())
    } else {
        Err(ValidateError::Placement { child, parent })
    }
}

/// Every action in `root` whose parent cannot hold it, with the reason.
pub fn misplaced_actions(
    root: &Action,
) -> Vec<(
    sqyre_next_domain::EntityId<sqyre_next_domain::kind::Action>,
    ValidateError,
)> {
    fn collect(
        action: &Action,
        out: &mut Vec<(
            sqyre_next_domain::EntityId<sqyre_next_domain::kind::Action>,
            ValidateError,
        )>,
    ) {
        let parent = action.action_type();
        for child in action.children() {
            if !sqyre_next_domain::placement_allows(parent, child.action_type()) {
                out.push((
                    child.id,
                    ValidateError::Placement {
                        child: child.action_type(),
                        parent,
                    },
                ));
            }
            collect(child, out);
        }
        if let Some(else_kids) = action.else_children() {
            for child in else_kids {
                if !sqyre_next_domain::placement_allows(parent, child.action_type()) {
                    out.push((
                        child.id,
                        ValidateError::Placement {
                            child: child.action_type(),
                            parent,
                        },
                    ));
                }
                collect(child, out);
            }
        }
    }

    let mut out = Vec::new();
    collect(root, &mut out);
    out
}

fn validate_action_tree_with(
    action: &Action,
    macro_: Option<&Macro>,
    mode: ActionValidationMode,
) -> Result<()> {
    validate_action_with(action, macro_, mode)?;
    for child in action.children() {
        check_child_placement(action.action_type(), child.action_type())?;
        validate_action_tree_with(child, macro_, mode)?;
    }
    if let Some(else_kids) = action.else_children() {
        for child in else_kids {
            check_child_placement(action.action_type(), child.action_type())?;
            validate_action_tree_with(child, macro_, mode)?;
        }
    }
    Ok(())
}

/// `name` checked as a name of `kind`, the error naming it and keeping the
/// rule it broke.
pub fn validate_named(kind: EntityKind, name: &str) -> Result<()> {
    validate_name(kind, name).map_err(|e| ValidateError::InvalidName {
        kind,
        name: name.into(),
        source: Box::new(e),
    })
}

/// Validate a macro's delays and full action tree (for load / pre-run
/// gates). Its name is its key's, checked with [`validate_named`].
pub fn validate_macro(macro_: &Macro) -> Result<()> {
    check_macro_delay("global delay", macro_.meta.global_delay)?;
    check_macro_delay("keyboard delay", macro_.meta.keyboard_delay)?;
    check_macro_delay("mouse delay", macro_.meta.mouse_delay)?;
    check_variable_starts(macro_)?;
    validate_action_tree(&macro_.root, Some(macro_))
}

/// Whether a declaration's starting value may stand: empty (no
/// starting value), or — for a Number variable — a number, integer
/// or decimal. Text and Auto starting values are never checked.
pub fn number_variable_start_ok(decl: &sqyre_next_domain::VariableDecl) -> bool {
    use sqyre_next_domain::VariableType;
    if decl.type_ != VariableType::Number {
        return true;
    }
    let trimmed = decl.initial_value.trim();
    trimmed.is_empty()
        || trimmed.parse::<i64>().is_ok()
        || trimmed.parse::<f64>().is_ok_and(|value| value.is_finite())
}

/// Every declared Number variable's starting value is empty (no
/// starting value) or a number — integer or decimal.
fn check_variable_starts(macro_: &Macro) -> Result<()> {
    for (_id, name, decl) in macro_.variable_decls.entries() {
        if !number_variable_start_ok(decl) {
            return Err(ValidateError::NumberVariableStart { name: name.clone() });
        }
    }
    Ok(())
}

fn check_macro_delay(field: &'static str, value: i32) -> Result<()> {
    let range = Bounded::MACRO_DELAY;
    if range.contains(f64::from(value)) {
        Ok(())
    } else {
        Err(ValidateError::MacroDelayOutOfRange { field, range })
    }
}

#[cfg(test)]
mod env;

#[cfg(test)]
mod message_snapshot;

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_domain::ForEachCell;
    use sqyre_next_domain::NavigateKey;
    use sqyre_next_domain::SetVariable;
    use sqyre_next_domain::Wait;
    use sqyre_next_domain::{Conditional, Loop};
    use sqyre_next_domain::{FocusWindow, RunMacro};
    use sqyre_next_domain::{Millis, Move};

    /// A target that is not an item reference is reported, saving
    /// included; a variable and a variant pass.
    #[test]
    fn a_malformed_item_target_is_reported_on_save() {
        use sqyre_next_domain::test_support::blank_with;
        let search = |targets: &[&str]| {
            blank_with(ActionType::ImageSearch, |kind| {
                if let ActionKind::ImageSearch(d) = kind {
                    d.targets = targets.iter().copied().map(ItemRef::parse).collect();
                }
            })
        };
        for bad in ["Bag", "Game~{x}", "Game~"] {
            let error = validate_action_persist(&search(&["Game~Bag", bad]), None).unwrap_err();
            assert!(
                matches!(
                    &error,
                    ValidateError::Action {
                        problem: ActionProblem::NotAnItem { text, .. },
                        ..
                    } if text == bad
                ),
                "{bad:?}: {error:?}"
            );
        }
        let good = search(&["Game~Bag", "game~bag~Gold", "{Items}"]);
        assert!(validate_action_persist(&good, None).is_ok());
    }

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
        use sqyre_next_domain::{ProgramEntityKind, QUICK_ACCESS_HUB_NAME, TEMPORARY_PROGRAM};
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
            let rule = kind.spec().name_rule;
            assert!(validate_name(kind, "Farm").is_ok(), "{kind}");
            assert_eq!(
                validate_name(kind, "").is_err(),
                rule != NameRule::Optional,
                "{kind}"
            );
            assert_eq!(
                validate_name(kind, "bad~name").is_err(),
                rule == NameRule::FileName,
                "{kind}"
            );
            assert_eq!(
                validate_name(kind, "a{b}").is_err(),
                rule == NameRule::Variable,
                "{kind}"
            );
        }
    }

    /// Every bounded field accepts its min and max and rejects one step past
    /// either end with `OutOfRange` — even for Persist, so bad values never
    /// save, and before any other problem the action has.
    #[test]
    fn bounded_fields_accept_their_range_and_reject_outside_it() {
        use crate::message_snapshot::{bounded_cases, with_bounded};
        for case in bounded_cases() {
            let (t, field, range) = (case.action, case.field.key, case.range);
            for ok in [range.min, range.max] {
                let a = with_bounded(&case, ok).expect("a value in range is held");
                // The field's own range accepts its ends. (A cross-field
                // rule may still reject the whole action with a different
                // OutOfRange — smooth low past smooth high — which has its
                // own test; it must not mask this one's promise.)
                assert!(
                    !matches!(
                        validate_action_persist(&a, None),
                        Err(ValidateError::OutOfRange {
                            field: f,
                            range: r,
                            ..
                        }) if f == case.field && r == case.range
                    ),
                    "{t:?} {field} = {ok}"
                );
            }
            for bad in [range.min - case.step, range.max + case.step] {
                let Some(a) = with_bounded(&case, bad) else {
                    assert!(
                        bad < 1.0,
                        "{t:?} {field}: only below 1 goes unheld, not {bad}"
                    );
                    continue;
                };
                assert_eq!(
                    validate_action_persist(&a, None),
                    Err(ValidateError::OutOfRange {
                        action: t,
                        field: case.field,
                        range,
                    }),
                    "{t:?} {field} = {bad}"
                );
            }
        }
    }

    #[test]
    fn macro_delays_accept_their_range_and_reject_outside_it() {
        let range = Bounded::MACRO_DELAY;
        let mut macro_ = Macro::new(0, Vec::new());

        for ok in [range.min as i32, range.max as i32] {
            macro_.meta.global_delay = ok;
            macro_.meta.keyboard_delay = ok;
            macro_.meta.mouse_delay = ok;
            assert!(validate_macro(&macro_).is_ok(), "delay {ok}");
        }
        for bad in [range.min as i32 - 1, range.max as i32 + 1] {
            for field in 0..3 {
                macro_.meta.global_delay = 0;
                macro_.meta.keyboard_delay = 0;
                macro_.meta.mouse_delay = 0;
                match field {
                    0 => macro_.meta.global_delay = bad,
                    1 => macro_.meta.keyboard_delay = bad,
                    _ => macro_.meta.mouse_delay = bad,
                }
                assert!(
                    matches!(
                        validate_macro(&macro_),
                        Err(ValidateError::MacroDelayOutOfRange { .. })
                    ),
                    "field {field} delay {bad}"
                );
            }
        }
    }

    #[test]
    fn entry_check_has_ok_warn_and_error_outcomes() {
        assert_eq!(EntryCheck::Ok, EntryCheck::from(Ok(())));
        assert_eq!(
            EntryCheck::from(Err(ValidateError::EmptyName)),
            EntryCheck::Error(ValidateError::EmptyName)
        );
        let unknown = || UnknownVariables(vec!["x".into()]);
        assert_eq!(EntryCheck::Warn(unknown()), EntryCheck::Warn(unknown()));
        assert!(!EntryCheck::Warn(unknown()).blocks_submit());
    }

    #[test]
    fn out_of_range_names_action_field_and_bounds() {
        let field = ActionType::Ocr
            .fields()
            .iter()
            .find(|f| f.key == "resize")
            .expect("resize");
        let e = ValidateError::OutOfRange {
            action: ActionType::Ocr,
            field,
            range: Bounded::OCR_RESIZE,
        };
        assert_eq!(e.to_string(), "OCR: Resize must be between 0.01 and 10");
    }
    use sqyre_next_domain::{
        CoordRef, DetectionBranch, Key, PressState, ScalarValue, VariableAssignment, VariableDecl,
        VariableType,
    };

    /// Detection branch whose WaitUntilFound waits a negative time (invalid).
    fn bad_wait_detection() -> sqyre_next_domain::DetectionBranch {
        sqyre_next_domain::DetectionBranch {
            wait: sqyre_next_domain::WaitTilFoundConfig {
                repeat_mode: sqyre_next_domain::RepeatMode::WaitUntilFound,
                wait_til_found_seconds: sqyre_next_domain::Seconds(Some(-1.0)),
                ..Default::default()
            },
            ..Default::default()
        }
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
    fn looks_like_expression_cases() {
        assert!(!looks_like_expression(""));
        assert!(!looks_like_expression("plain_name"));
        assert!(looks_like_expression("a + b"));
        assert!(looks_like_expression("{x}"));
        assert!(looks_like_expression("100%"));
    }

    #[test]
    fn unknown_variables_lists_each_once_in_order() {
        let mut m = Macro::new(0, vec![]);
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("known"),
            VariableDecl {
                type_: VariableType::Number,
                initial_value: "1".into(),
                ..Default::default()
            },
        );
        // No macro / empty text → no warning.
        assert_eq!(unknown_variables("{x}", None), None);
        assert_eq!(unknown_variables("  ", Some(&m)), None);
        // Known vars and empty-name refs produce no warning.
        assert_eq!(unknown_variables("{known}", Some(&m)), None);
        let one = unknown_variables("{a}", Some(&m)).unwrap();
        assert_eq!(one.to_string(), "unknown variable \"a\"");
        let many = unknown_variables("{b} {a} {a}", Some(&m)).unwrap();
        assert_eq!(many.to_string(), "unknown variables: a, b");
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

    /// Variable names refuse control chars, braces and reserved built-ins
    /// (including per-monitor ones), but a name merely containing one is fine.
    #[test]
    fn variable_name_rejects_control_chars_braces_and_builtins() {
        for name in ["ok", "myStackMax"] {
            assert!(validate_variable_name(name).is_ok(), "{name:?}");
        }
        for name in [
            "tab\tname",
            "new\nline",
            "{x}",
            "StackMax",
            "Row",
            "CellX",
            "CellCount",
            "monitor1Width",
            "Monitor12Height",
        ] {
            assert!(validate_variable_name(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn assignment_rejects_expression() {
        assert!(validate_variable_assignment_name("a+1").is_err());
    }

    #[test]
    fn search_area_literal_bounds() {
        assert!(validate_search_area_literal_bounds("0", "0", "10", "10").is_ok());
        assert!(validate_search_area_literal_bounds("10", "10", "10", "10").is_err());
        assert!(validate_search_area_literal_bounds("{a}", "0", "10", "10").is_ok());
    }

    fn continue_key_wait(keys: &[Key]) -> Action {
        Action::new(ActionKind::continue_key_wait("", keys.to_vec(), false))
    }

    use sqyre_next_domain::test_support::{blank_with, set_var};

    fn key(key: Key) -> Action {
        sqyre_next_domain::test_support::key_action(key, PressState::Down)
    }

    #[test]
    fn validate_action_continue_key_wait_requires_continue_key() {
        assert!(validate_action(&continue_key_wait(&[]), None).is_err());
    }

    #[test]
    fn validate_action_tree_walks_children() {
        let root = Action::new(ActionKind::Loop(Loop {
            name: "root".into(),
            count: Some(sqyre_next_domain::Count::Times(1)),
            condition: None,
            subactions: vec![key(Key::A), continue_key_wait(&[])],
        }));
        assert!(validate_action(&root, None).is_ok());
        let err = validate_action_tree(&root, None).unwrap_err();
        assert_eq!(err.to_string(), "Wait: record Continue keys");
    }

    #[test]
    fn validate_action_tree_rejects_misplaced_navigate_key() {
        let mut key = Action::blank(ActionType::NavigateKey);
        if let ActionKind::NavigateKey(NavigateKey { chord, .. }) = &mut key.kind {
            *chord = vec![Key::F1];
        }
        let root = Action::new(ActionKind::Loop(Loop {
            name: "root".into(),
            count: Some(sqyre_next_domain::Count::Times(1)),
            condition: None,
            subactions: vec![key],
        }));
        let err = validate_action_tree(&root, None).unwrap_err();
        assert_eq!(
            err,
            ValidateError::Placement {
                child: ActionType::NavigateKey,
                parent: ActionType::Loop,
            }
        );
    }

    #[test]
    fn validate_action_tree_rejects_non_key_inside_navigate_select() {
        let mut select = Action::blank(ActionType::NavigateSelect);
        select
            .children_mut()
            .expect("navigate select children")
            .push(Action::blank(ActionType::Wait));
        let root = Action::new(ActionKind::Loop(Loop {
            name: "root".into(),
            count: Some(sqyre_next_domain::Count::Times(1)),
            condition: None,
            subactions: vec![select],
        }));
        let err = validate_action_tree(&root, None).unwrap_err();
        assert_eq!(
            err,
            ValidateError::Placement {
                child: ActionType::Wait,
                parent: ActionType::NavigateSelect,
            }
        );
    }

    #[test]
    fn misplaced_actions_finds_each_misplaced_node() {
        let key = Action::blank(ActionType::NavigateKey);
        let key_id = key.id;
        let mut select = Action::blank(ActionType::NavigateSelect);
        let wait = Action::blank(ActionType::Wait);
        let wait_id = wait.id;
        select
            .children_mut()
            .expect("navigate select children")
            .push(wait);
        let root = Action::new(ActionKind::Loop(Loop {
            name: "root".into(),
            count: Some(sqyre_next_domain::Count::Times(1)),
            condition: None,
            subactions: vec![key, select],
        }));
        let ids: Vec<_> = misplaced_actions(&root)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert!(ids.contains(&key_id), "misplaced key reported");
        assert!(ids.contains(&wait_id), "misplaced wait reported");
    }

    #[test]
    fn validate_action_focus_window_previous_needs_no_target() {
        let focus = |previous| {
            Action::new(ActionKind::FocusWindow(FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous,
            }))
        };
        assert!(validate_action(&focus(false), None).is_err());
        assert!(validate_action(&focus(true), None).is_ok());
    }

    /// Set accepts an empty value and a well-formed expression; it needs a
    /// variable name and reports a malformed expression by assignment row.
    #[test]
    fn validate_action_set_checks_name_and_expression() {
        let mut m = Macro::new(0, vec![]);
        m.init_runtime_variables();
        let set = |name, value: &str| set_var(name, ScalarValue::String(value.into()));
        assert!(validate_action(&set("out", ""), None).is_ok());
        assert!(validate_action(&set("sum", "1 + 2"), Some(&m)).is_ok());
        assert!(validate_action(&set("", "1"), None).is_err());
        let err = validate_action(&set("sum", "1 + "), Some(&m)).unwrap_err();
        assert!(
            err.to_string().starts_with("Set: Value in Assignments 1: "),
            "{err}"
        );
    }

    #[test]
    fn validate_set_variable_value_examples() {
        let mut m = Macro::new(0, vec![]);
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("x"),
            VariableDecl {
                type_: VariableType::Number,
                initial_value: "5".into(),
                description: String::new(),
            },
        );
        m.init_runtime_variables();

        assert!(!validate_set_variable_value("hello world", Some(&m)).blocks_submit());
        assert!(!validate_set_variable_value("Mistfall Hunter Item", None).blocks_submit());
        assert!(!validate_set_variable_value("1+{x}", Some(&m)).blocks_submit());
        let missing = validate_set_variable_value("{missing}", Some(&m));
        assert!(!missing.blocks_submit());
        assert!(matches!(missing, EntryCheck::Warn(_)));
        assert!(validate_set_variable_value("1 + ", Some(&m)).blocks_submit());
    }

    #[test]
    fn action_warnings_name_unknown_variables_at_their_fields() {
        use sqyre_next_domain::test_support::set_var;
        let mut m = Macro::new(0, vec![]);
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("x"),
            VariableDecl {
                type_: VariableType::Number,
                initial_value: "5".into(),
                description: String::new(),
            },
        );
        m.init_runtime_variables();

        let known = set_var("out", ScalarValue::String("{x} + 1".into()));
        assert!(
            action_unknown_variable_warnings(&known, &m).is_empty(),
            "a known variable warns nowhere"
        );

        let missing = set_var("out", ScalarValue::String("{missing}".into()));
        let warnings = action_unknown_variable_warnings(&missing, &m);
        assert_eq!(warnings.len(), 1, "one warning: {warnings:?}");
        assert_eq!(
            warnings[0].path,
            [
                WarningSeg::Field("assignments"),
                WarningSeg::Row(0),
                WarningSeg::Field("value"),
            ],
            "the warning sits on the value field of the first row"
        );
        assert_eq!(
            warnings[0].unknown.to_string(),
            "unknown variable \"missing\"",
        );
    }

    #[test]
    fn preview_calculate_examples() {
        use sqyre_next_domain::{root_loop, Action, ActionKind, VariableAssignment};

        let mut m = Macro::new(0, vec![]);
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("count"),
            VariableDecl {
                type_: VariableType::Number,
                initial_value: "5".into(),
                description: String::new(),
            },
        );
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("label"),
            VariableDecl {
                type_: VariableType::Text,
                initial_value: String::new(),
                description: String::new(),
            },
        );
        m.root = root_loop(vec![Action::new(ActionKind::SetVariable(SetVariable {
            assignments: vec![VariableAssignment::new(
                "result",
                sqyre_next_domain::ScalarValue::String("0".into()),
            )],
        }))]);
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
        let a = Action::new(ActionKind::SetVariable(SetVariable {
            assignments: vec![VariableAssignment::new(
                "a+b",
                sqyre_next_domain::ScalarValue::String("1+1".into()),
            )],
        }));
        let err = validate_action(&a, None).unwrap_err();
        assert!(
            err.to_string()
                .starts_with("Set: Variable in Assignments 1 \"a+b\": "),
            "{err}"
        );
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
        let mut m = Macro::new(0, vec![]);
        m.variable_decls.insert(
            sqyre_next_domain::EntityName::new("x"),
            VariableDecl {
                type_: VariableType::Number,
                initial_value: "5".into(),
                description: String::new(),
            },
        );
        m.init_runtime_variables();
        let ok = validate_variable_references("{x}", Some(&m));
        assert!(!ok.blocks_submit());
        assert!(matches!(ok, EntryCheck::Ok));
        let warn = validate_variable_references("{missing}", Some(&m));
        assert!(!warn.blocks_submit());
        assert!(matches!(warn, EntryCheck::Warn(_)));
    }

    #[test]
    fn validate_image_search_requires_target_and_wait_seconds_in_range() {
        let empty = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                tolerance: 0.95,
                blur: 5,
                detection: DetectionBranch {
                    search_area: CoordRef::area("Game", "Box"),
                    ..Default::default()
                },
                ..Default::default()
            },
        )));
        assert_eq!(
            validate_action(&empty, None).unwrap_err().to_string(),
            "Image Search: add at least one target item or include (+ ) tag"
        );
        // Persist allows saving without items; tree/run still flag via Complete.
        assert!(validate_action_persist(&empty, None).is_ok());

        let tags_only = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                target_tags: vec!["+weapon".into()],
                tolerance: 0.95,
                blur: 5,
                detection: DetectionBranch {
                    search_area: CoordRef::area("Game", "Box"),
                    ..Default::default()
                },
                ..Default::default()
            },
        )));
        assert!(validate_action(&tags_only, None).is_ok());

        let bad_wait = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                targets: vec![ItemRef::parse("Game~Item")],
                tolerance: 0.95,
                blur: 5,
                detection: DetectionBranch {
                    search_area: CoordRef::area("Game", "Box"),
                    ..bad_wait_detection()
                },
                ..Default::default()
            },
        )));
        assert!(validate_action(&bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("Wait seconds must be between 0 and"));
        assert!(validate_action_persist(&bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("Wait seconds must be between 0 and"));

        // Empty targets must not mask a bad wait on persist.
        let empty_bad_wait = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                tolerance: 0.95,
                blur: 5,
                detection: bad_wait_detection(),
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&empty_bad_wait, None)
            .unwrap_err()
            .to_string()
            .contains("Wait seconds must be between 0 and"));
    }

    #[test]
    fn validate_find_pixel_requires_color() {
        let a = Action::new(ActionKind::FindPixel(Box::new(
            sqyre_next_domain::FindPixel {
                target_color: ColorSource::Unset,
                ..Default::default()
            },
        )));
        // A value, unlike a reference, blocks saving too.
        assert_eq!(
            validate_action_persist(&a, None).unwrap_err().to_string(),
            "Find pixel: set Target color"
        );
    }

    #[test]
    fn a_loop_count_is_a_whole_number_from_zero_or_an_expression() {
        let looped = |count: Option<&str>| {
            Action::new(ActionKind::Loop(Loop {
                name: "l".into(),
                count: count.map(sqyre_next_domain::Count::parse),
                condition: None,
                subactions: vec![],
            }))
        };
        for count in [None, Some("0"), Some("3"), Some("{n}*2")] {
            assert!(
                validate_action_persist(&looped(count), None).is_ok(),
                "{count:?}"
            );
        }
        for text in ["-1", "many"] {
            assert_eq!(
                validate_action_persist(&looped(Some(text)), None)
                    .unwrap_err()
                    .to_string(),
                format!(
                    "Loop: Count: {text:?} is not a count (a whole number from 0, or an expression)"
                )
            );
        }
    }

    #[test]
    fn a_colour_is_a_literal_or_one_variable() {
        let pixel = |text: &str| {
            Action::new(ActionKind::FindPixel(Box::new(
                sqyre_next_domain::FindPixel {
                    target_color: ColorSource::parse(text),
                    ..Default::default()
                },
            )))
        };
        for text in ["#00FF00", "0f0", "{Shade}"] {
            assert!(
                validate_action_persist(&pixel(text), None).is_ok(),
                "{text}"
            );
        }
        for text in ["green", "#{Shade}"] {
            assert_eq!(
                validate_action_persist(&pixel(text), None).unwrap_err().to_string(),
                format!(
                    "Find pixel: Target color: {text:?} is not a colour (#RRGGBB, or one {{variable}})"
                )
            );
        }
    }

    #[test]
    fn validate_navigate_key_requires_chord() {
        let a = Action::new(ActionKind::NavigateKey(NavigateKey {
            name: String::new(),
            chord: vec![],
            exit: false,
            subactions: vec![],
        }));
        assert_eq!(
            validate_action(&a, None).unwrap_err().to_string(),
            "Nav Key: record Chord"
        );
    }

    #[test]
    fn validate_for_each_cell_requires_collection_range() {
        let empty = Action::new(ActionKind::ForEachCell(ForEachCell {
            name: String::new(),
            cells: CoordRef::Unset,
            subactions: vec![],
        }));
        assert_eq!(
            validate_action(&empty, None).unwrap_err().to_string(),
            "For each cell: set Cells"
        );
        // A reference may be saved empty; only running needs it.
        assert!(validate_action_persist(&empty, None).is_ok());

        let desktop = Action::new(ActionKind::ForEachCell(ForEachCell {
            name: String::new(),
            cells: CoordRef::area("Game", "Box"),
            subactions: vec![],
        }));
        assert!(validate_action(&desktop, None)
            .unwrap_err()
            .to_string()
            .contains("must be a search-area cell range"));

        let ok = Action::new(ActionKind::ForEachCell(ForEachCell {
            name: String::new(),
            cells: CoordRef::cells(
                "Game",
                "Grid",
                sqyre_next_domain::CellSelection::from_range(1, 1, 2, 2),
            ),
            subactions: vec![],
        }));
        assert!(validate_action(&ok, None).is_ok());
    }

    #[test]
    fn validate_move_requires_point() {
        let a = Action::new(ActionKind::Move(Move {
            point: CoordRef::Unset,
            smooth: false,
            smooth_low: 0.05,
            smooth_high: 0.2,
            smooth_delay_ms: Millis(1),
        }));
        assert_eq!(
            validate_action(&a, None).unwrap_err().to_string(),
            "Mouse Move: set Point"
        );
        assert!(validate_action_persist(&a, None).is_ok());
    }

    #[test]
    fn validate_move_accepts_catalog_point_ref() {
        let a = Action::new(ActionKind::Move(Move {
            point: CoordRef::point("General", "Windows"),
            smooth: false,
            smooth_low: 0.05,
            smooth_high: 0.2,
            smooth_delay_ms: Millis(1),
        }));
        assert!(validate_action(&a, None).is_ok());
    }

    fn move_to(point: &str) -> Action {
        Action::new(ActionKind::Move(Move {
            point: CoordRef::parse(point),
            smooth: false,
            smooth_low: 0.05,
            smooth_high: 0.2,
            smooth_delay_ms: Millis(1),
        }))
    }

    #[test]
    fn a_reference_must_name_its_program_or_be_one_variable() {
        for text in ["Spot", "Game~{name}"] {
            let a = move_to(text);
            let error = format!(
                "Mouse Move: Point: {text:?} is not a point reference (Program~Name, or one {{variable}})"
            );
            assert_eq!(validate_action(&a, None).unwrap_err().to_string(), error);
            assert_eq!(
                validate_action_persist(&a, None).unwrap_err().to_string(),
                error
            );
        }
        assert!(validate_action(&move_to("{Target}"), None).is_ok());
        assert!(validate_action(&move_to("Game~Grid@1,1-1,1"), None).is_ok());
    }

    #[test]
    fn for_each_cell_takes_its_cells_from_a_variable() {
        let a = Action::new(ActionKind::ForEachCell(ForEachCell {
            name: String::new(),
            cells: CoordRef::parse("{Area}"),
            subactions: vec![],
        }));
        assert!(validate_action(&a, None).is_ok());
    }

    #[test]
    fn validate_detection_requires_search_area_on_complete() {
        let image = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_next_domain::ImageSearch {
                targets: vec![ItemRef::parse("Game~Item")],
                tolerance: 0.95,
                blur: 5,
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&image, None).is_ok());
        assert!(validate_action(&image, None)
            .unwrap_err()
            .to_string()
            .contains("set Search area"));

        let ocr = Action::new(ActionKind::Ocr(Box::new(sqyre_next_domain::Ocr {
            target: "ok".into(),
            resize: 1.0,
            ..Default::default()
        })));
        assert!(validate_action_persist(&ocr, None).is_ok());
        assert!(validate_action(&ocr, None)
            .unwrap_err()
            .to_string()
            .contains("set Search area"));

        let pixel = Action::new(ActionKind::FindPixel(Box::new(
            sqyre_next_domain::FindPixel {
                target_color: sqyre_next_domain::Rgb::WHITE.into(),
                ..Default::default()
            },
        )));
        assert!(validate_action_persist(&pixel, None).is_ok());
        assert!(validate_action(&pixel, None)
            .unwrap_err()
            .to_string()
            .contains("set Search area"));
    }

    #[test]
    fn validate_run_macro_requires_name() {
        let a = Action::new(ActionKind::RunMacro(RunMacro {
            macro_name: sqyre_next_domain::EntityName::default(),
        }));
        assert_eq!(
            validate_action(&a, None).unwrap_err().to_string(),
            "Run macro: set Macro"
        );
        assert!(validate_action_persist(&a, None).is_ok());
    }

    #[test]
    fn validate_conditional_requires_clause_operands() {
        let a = Action::new(ActionKind::Conditional(Conditional {
            name: "c".into(),
            condition: sqyre_next_domain::Condition {
                match_mode: sqyre_next_domain::MatchMode::All,
                clauses: vec![sqyre_next_domain::ConditionClause {
                    left: ScalarValue::String(String::new()),
                    operator: sqyre_next_domain::ConditionOperator::Equals,
                    right: ScalarValue::String("x".into()),
                }],
            },
            subactions: vec![],
            else_actions: vec![],
        }));
        assert_eq!(
            validate_action(&a, None).unwrap_err().to_string(),
            "If: set Left in Clauses 1"
        );
    }

    fn condition_on(operator: sqyre_next_domain::ConditionOperator, right: &str) -> Action {
        Action::new(ActionKind::Loop(Loop {
            name: "w".into(),
            count: None,
            condition: Some(sqyre_next_domain::Condition {
                match_mode: sqyre_next_domain::MatchMode::All,
                clauses: vec![sqyre_next_domain::ConditionClause {
                    left: ScalarValue::String("x".into()),
                    operator,
                    right: ScalarValue::String(right.into()),
                }],
            }),
            subactions: vec![],
        }))
    }

    /// action-tree.md: a Loop repeats while its condition holds when it has
    /// one; a condition that is on needs a clause, as an If's does.
    #[test]
    fn a_loop_needs_a_clause_only_while_its_condition_is_on() {
        let looping = |condition| {
            Action::new(ActionKind::Loop(Loop {
                name: "l".into(),
                count: None,
                condition,
                subactions: vec![],
            }))
        };
        assert!(validate_action(&looping(None), None).is_ok());
        assert_eq!(
            validate_action(&looping(Some(Default::default())), None)
                .unwrap_err()
                .to_string(),
            "Loop: add Clauses"
        );
    }

    #[test]
    fn a_unary_clause_ignores_its_right_operand() {
        use sqyre_next_domain::ConditionOperator::{Equals, IsSet};
        assert_eq!(
            validate_action(&condition_on(Equals, ""), None)
                .unwrap_err()
                .to_string(),
            "Loop: set Right in Clauses 1"
        );
        assert!(validate_action(&condition_on(IsSet, ""), None).is_ok());
        assert!(validate_action(&condition_on(IsSet, "1 +"), None).is_ok());
    }

    #[test]
    fn a_field_the_mode_does_not_use_is_not_checked() {
        let timed = blank_with(ActionType::Wait, |k| {
            if let ActionKind::Wait(Wait { continue_key, .. }) = k {
                continue_key.clear();
            }
        });
        assert!(validate_action(&timed, None).is_ok());
        let continue_mode = blank_with(ActionType::Wait, |k| {
            if let ActionKind::Wait(Wait {
                mode,
                time,
                continue_key,
                ..
            }) = k
            {
                *mode = WaitMode::ContinueKey;
                time.0 = ScalarValue::String("${".into());
                *continue_key = vec![Key::Space];
            }
        });
        assert!(validate_action(&continue_mode, None).is_ok());
        let straight = blank_with(ActionType::Move, |k| {
            if let ActionKind::Move(Move {
                smooth, smooth_low, ..
            }) = k
            {
                *smooth = false;
                *smooth_low = 99.0;
            }
        });
        assert!(
            !matches!(
                validate_action(&straight, None),
                Err(ValidateError::OutOfRange { .. })
            ),
            "an unused smooth curve is not range-checked"
        );
    }

    /// Smooth low past smooth high is a field problem on the low
    /// field, only while Smooth is on (decision 4).
    #[test]
    fn smooth_low_above_high_is_rejected_only_while_smooth() {
        use sqyre_next_domain::test_support::blank_with;

        let moved = |smooth: bool, low: f64, high: f64| {
            blank_with(ActionType::Move, |k| {
                if let ActionKind::Move(m) = k {
                    m.point = sqyre_next_domain::CoordRef::point("Game", "Spot");
                    m.smooth = smooth;
                    m.smooth_low = low;
                    m.smooth_high = high;
                }
            })
        };
        let inverted = moved(true, 0.5, 0.2);
        let error = validate_action(&inverted, None).expect_err("low above high");
        assert_eq!(
            error,
            ValidateError::OutOfRange {
                action: ActionType::Move,
                field: Move::SMOOTH_LOW.spec(),
                range: Bounded::new("smooth low", 0.0, 0.2),
            }
        );
        assert_eq!(
            error.to_string(),
            "Mouse Move: Smooth low must be between 0 and 0.2"
        );
        // Equal ends are fine, and Smooth off ignores both fields.
        assert!(validate_action(&moved(true, 0.2, 0.2), None).is_ok());
        assert!(validate_action(&moved(false, 0.5, 0.2), None).is_ok());
        // Persist mode rejects it too (a range problem blocks saving).
        assert!(validate_action_persist(&inverted, None).is_err());
    }

    #[test]
    fn validate_conditional_allows_spaced_string_literals() {
        let a = Action::new(ActionKind::Conditional(Conditional {
            name: "c".into(),
            condition: sqyre_next_domain::Condition {
                match_mode: sqyre_next_domain::MatchMode::All,
                clauses: vec![sqyre_next_domain::ConditionClause {
                    left: ScalarValue::String("{ItemName}".into()),
                    operator: sqyre_next_domain::ConditionOperator::Equals,
                    right: ScalarValue::String("Mistfall Hunter Item Top".into()),
                }],
            },
            subactions: vec![],
            else_actions: vec![],
        }));
        assert!(validate_action(&a, None).is_ok());
    }

    /// Each relevance rule (I21): the field is ignored exactly in the mode
    /// that does not use it, and an invalid value there blocks nothing until
    /// the mode uses it.
    #[test]
    fn ignored_fields_are_unchecked_until_their_mode_uses_them() {
        use sqyre_next_domain::test_support::blank_with;
        use sqyre_next_domain::Visit;
        use sqyre_next_domain::{
            ActionType, ConditionClause, ConditionOperator, ItemSortBy, RepeatMode, ScalarValue,
            WaitMode,
        };
        let detection = |repeat: RepeatMode| {
            blank_with(ActionType::ImageSearch, |k| {
                if let ActionKind::ImageSearch(d) = k {
                    d.name = "x".into();
                    d.targets = vec![ItemRef::parse("Game~Potion")];
                    d.detection.wait.repeat_mode = repeat;
                    d.detection.wait.wait_til_found_seconds =
                        sqyre_next_domain::Seconds(Some(-1.0));
                    d.detection.wait.wait_til_found_interval_ms =
                        sqyre_next_domain::Millis(std::num::NonZeroU32::new(u32::MAX));
                }
            })
        };
        let sorted = |by: ItemSortBy| {
            blank_with(ActionType::ImageSearch, |k| {
                if let ActionKind::ImageSearch(d) = k {
                    d.sort_by = by;
                }
            })
        };
        let moved = |smooth: bool| {
            blank_with(ActionType::Move, |k| {
                if let ActionKind::Move(Move {
                    point,
                    smooth: s,
                    smooth_low,
                    ..
                }) = k
                {
                    *point = sqyre_next_domain::CoordRef::point("Game", "Spot");
                    *s = smooth;
                    *smooth_low = 5.0;
                }
            })
        };
        let waited = |mode: WaitMode| {
            blank_with(ActionType::Wait, |k| {
                if let ActionKind::Wait(Wait { mode: m, .. }) = k {
                    *m = mode;
                }
            })
        };
        let focused = |previous: bool| {
            blank_with(ActionType::FocusWindow, |k| {
                if let ActionKind::FocusWindow(FocusWindow { previous: p, .. }) = k {
                    *p = previous;
                }
            })
        };
        let clause = |operator: ConditionOperator| ConditionClause {
            left: ScalarValue::String("${a}".into()),
            operator,
            right: ScalarValue::String(String::new()),
        };
        let condition = |operator: ConditionOperator| {
            blank_with(ActionType::Conditional, |k| {
                if let ActionKind::Conditional(Conditional { condition, .. }) = k {
                    condition.clauses = vec![clause(operator)];
                }
            })
        };

        // (action, field, ignored, whether validate passes)
        let cases: [(Action, &FieldSpec, bool, Option<bool>); 25] = [
            (
                detection(RepeatMode::Once),
                sqyre_next_domain::WaitTilFoundConfig::WAIT_TIL_FOUND_SECONDS.spec(),
                true,
                Some(true),
            ),
            (
                detection(RepeatMode::WaitUntilFound),
                sqyre_next_domain::WaitTilFoundConfig::WAIT_TIL_FOUND_SECONDS.spec(),
                false,
                Some(false),
            ),
            (
                detection(RepeatMode::Once),
                sqyre_next_domain::WaitTilFoundConfig::WAIT_TIL_FOUND_INTERVAL_MS.spec(),
                true,
                None,
            ),
            (
                detection(RepeatMode::WaitUntilFound),
                sqyre_next_domain::WaitTilFoundConfig::MAX_ITERATIONS.spec(),
                true,
                None,
            ),
            (
                detection(RepeatMode::RepeatUntilFound),
                sqyre_next_domain::WaitTilFoundConfig::MAX_ITERATIONS.spec(),
                false,
                None,
            ),
            (
                sorted(ItemSortBy::Manual),
                sqyre_next_domain::ImageSearch::SORT_THEN.spec(),
                true,
                None,
            ),
            (
                sorted(ItemSortBy::Name),
                sqyre_next_domain::ImageSearch::SORT_THEN.spec(),
                false,
                None,
            ),
            (
                sorted(ItemSortBy::Name),
                sqyre_next_domain::ImageSearch::TAG_PRIORITY.spec(),
                true,
                None,
            ),
            (
                sorted(ItemSortBy::Tags),
                sqyre_next_domain::ImageSearch::TAG_PRIORITY.spec(),
                false,
                None,
            ),
            (moved(false), Move::SMOOTH_LOW.spec(), true, Some(true)),
            (moved(true), Move::SMOOTH_LOW.spec(), false, Some(false)),
            (moved(false), Move::SMOOTH_HIGH.spec(), true, None),
            (moved(false), Move::SMOOTH_DELAY_MS.spec(), true, None),
            (moved(true), Move::SMOOTH_HIGH.spec(), false, None),
            (
                waited(WaitMode::Timed),
                Wait::CONTINUE_KEY.spec(),
                true,
                None,
            ),
            (waited(WaitMode::Timed), Wait::MESSAGE.spec(), true, None),
            (
                waited(WaitMode::Timed),
                Wait::PASS_THROUGH.spec(),
                true,
                None,
            ),
            (waited(WaitMode::ContinueKey), Wait::TIME.spec(), true, None),
            (
                waited(WaitMode::ContinueKey),
                Wait::CONTINUE_KEY.spec(),
                false,
                None,
            ),
            (
                waited(WaitMode::ContinueKey),
                Wait::MESSAGE.spec(),
                false,
                None,
            ),
            (
                waited(WaitMode::ContinueKey),
                Wait::PASS_THROUGH.spec(),
                false,
                None,
            ),
            (focused(true), FocusWindow::WINDOW_TITLE.spec(), true, None),
            (
                focused(false),
                FocusWindow::WINDOW_TITLE.spec(),
                false,
                None,
            ),
            (
                condition(ConditionOperator::IsSet),
                sqyre_next_domain::Condition::CLAUSES.spec(),
                false,
                Some(true),
            ),
            (
                condition(ConditionOperator::Equals),
                sqyre_next_domain::Condition::CLAUSES.spec(),
                false,
                Some(false),
            ),
        ];
        for (action, field, ignored, passes) in cases {
            let what = format!(
                "{} {} ({:?})",
                action.action_type().key(),
                field.key,
                action.kind
            );
            assert_eq!(action.kind.ignores(field), ignored, "{what}");
            if let Some(passes) = passes {
                let checked = validate_action(&action, None);
                assert_eq!(checked.is_ok(), passes, "{what}: {checked:?}");
            }
        }

        // A unary clause leaves its right side unchecked.
        assert!(clause(ConditionOperator::IsEmpty).ignores(&ConditionClause::RIGHT));
        assert!(!clause(ConditionOperator::Equals).ignores(&ConditionClause::RIGHT));
    }

    /// A declared Number variable whose starting value is not a number
    /// is a validation error on that variable; empty stays allowed, and
    /// Text/Auto values are never checked (owner, 2026-12-13).
    #[test]
    fn a_number_variable_start_must_be_a_number() {
        use sqyre_next_domain::{kind, VariableDecl, VariableType};
        fn with_decl(decl: VariableDecl) -> Macro {
            let mut macro_ = Macro::with_meta(sqyre_next_domain::MacroMeta::default());
            macro_.variable_decls.add(
                sqyre_next_domain::EntityName::<kind::Variable>::new("count"),
                decl,
            );
            macro_
        }
        let number = |initial: &str| VariableDecl {
            type_: VariableType::Number,
            initial_value: initial.to_string(),
            ..VariableDecl::default()
        };
        for good in ["", " ", "5", "-3", "2.5", "1e3"] {
            assert!(
                validate_macro(&with_decl(number(good))).is_ok(),
                "{good:?} must pass"
            );
        }
        for bad in ["abc", "1.2.3", "inf", "NaN", "five"] {
            let error = validate_macro(&with_decl(number(bad))).expect_err("must fail");
            assert!(
                matches!(error, ValidateError::NumberVariableStart { .. }),
                "{bad:?}: {error}"
            );
        }
        let text = VariableDecl {
            type_: VariableType::Text,
            initial_value: "abc".to_string(),
            ..VariableDecl::default()
        };
        assert!(validate_macro(&with_decl(text)).is_ok());
    }
}
