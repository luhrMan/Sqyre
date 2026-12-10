//! Pins what the tree and the tip show for every action type: a filled action
//! from the wire fixture and a blank one, each with its display params, its
//! tree params and its summary pills, in order. The field-table refactor must
//! not change this text except where its plan says so.
//!
//! Refresh with `SQYRE_UPDATE_DISPLAY_SNAPSHOT=1 cargo test -p sqyre-ui display_snapshot`.

use super::display::{ActionDisplay, DisplayParam};
use sqyre_domain::{Action, ActionType};
use std::fmt::Write as _;
use std::path::Path;

const EVERY_ACTION: &str =
    include_str!("../../../sqyre-serialize/tests/fixtures/every_action.yaml");
const SNAPSHOT: &str = "src/model/snapshots/display.txt";

fn params(out: &mut String, label: &str, params: &[DisplayParam]) {
    let _ = write!(out, "  {label}:");
    for p in params {
        let extra = if p.extra { " (extra)" } else { "" };
        let _ = write!(out, " [{} = {}{extra}]", p.label, p.value);
    }
    out.push('\n');
}

fn describe(out: &mut String, heading: &str, action: &Action) {
    let _ = writeln!(out, "{heading}");
    params(out, "params", &action.display_params());
    params(out, "tree", &action.display_params_for_tree());
    let _ = write!(out, "  pills:");
    for pill in action.tree_summary_pills() {
        match pill.prefix {
            Some(prefix) => {
                let _ = write!(out, " [{prefix}: {}]", pill.text);
            }
            None => {
                let _ = write!(out, " [{}]", pill.text);
            }
        }
    }
    out.push('\n');
}

fn render() -> String {
    let macro_ = sqyre_serialize::decode_macro_from_yaml(EVERY_ACTION).expect("decode fixture");
    let mut out = String::new();
    macro_.root.walk(&mut |action| {
        describe(
            &mut out,
            &format!("filled {}", action.action_type().key()),
            action,
        );
    });
    for &t in ActionType::ALL {
        describe(&mut out, &format!("blank {}", t.key()), &Action::blank(t));
    }
    out
}

#[test]
fn display_snapshot_matches() {
    let got = render();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    if std::env::var_os("SQYRE_UPDATE_DISPLAY_SNAPSHOT").is_some() {
        std::fs::create_dir_all(path.parent().expect("snapshot dir")).expect("create dir");
        std::fs::write(&path, &got).expect("write snapshot");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!("missing {SNAPSHOT}: {e} (set SQYRE_UPDATE_DISPLAY_SNAPSHOT=1 to write)")
    });
    assert!(
        got == want,
        "display snapshot changed (set SQYRE_UPDATE_DISPLAY_SNAPSHOT=1 to refresh)\n{}",
        first_difference(&want, &got)
    );
}

fn first_difference(want: &str, got: &str) -> String {
    want.lines()
        .zip(got.lines())
        .enumerate()
        .find(|(_, (w, g))| w != g)
        .map(|(i, (w, g))| format!("line {}:\n- {w}\n+ {g}", i + 1))
        .unwrap_or_else(|| "lengths differ".into())
}
