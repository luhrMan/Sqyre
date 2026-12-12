//! Shared child-iteration shell for every executor loop.

use crate::ctx::{Executor, RunChildrenFn};
use crate::error::{ExecError, FlowSignal, Result};
use sqyre_domain::{Action, Macro};

/// What one loop iteration did after its children returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoopFlow {
    Completed,
    Break,
    Continue,
}

/// Run one iteration's children, converting only Break / Continue control flow.
///
/// Stopped and ordinary failures are not converted. The caller owns
/// per-iteration setup, iteration advancement, cleanup, and which flow results
/// apply at its boundary.
pub(crate) fn run_loop_children(
    exec: &mut Executor<'_>,
    children: &[Action],
    macro_: &mut Macro,
    run_children: RunChildrenFn,
) -> Result<LoopFlow> {
    match run_children(exec, children, macro_) {
        Ok(()) => Ok(LoopFlow::Completed),
        Err(ExecError::Flow(FlowSignal::Break)) => Ok(LoopFlow::Break),
        Err(ExecError::Flow(FlowSignal::Continue)) => Ok(LoopFlow::Continue),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::RecordingBackend;

    enum Expected {
        Flow(LoopFlow),
        Stopped,
        Failed(&'static str),
    }

    fn run_completed(_: &mut Executor<'_>, _: &[Action], _: &mut Macro) -> Result<()> {
        Ok(())
    }

    fn run_break(_: &mut Executor<'_>, _: &[Action], _: &mut Macro) -> Result<()> {
        Err(FlowSignal::Break.into())
    }

    fn run_continue(_: &mut Executor<'_>, _: &[Action], _: &mut Macro) -> Result<()> {
        Err(FlowSignal::Continue.into())
    }

    fn run_stopped(_: &mut Executor<'_>, _: &[Action], _: &mut Macro) -> Result<()> {
        Err(FlowSignal::Stopped.into())
    }

    fn run_failed(_: &mut Executor<'_>, _: &[Action], _: &mut Macro) -> Result<()> {
        Err(ExecError::Message("boom".into()))
    }

    #[test]
    fn child_results_map_without_swallowing_other_errors() {
        let cases = [
            (
                "completed",
                run_completed as RunChildrenFn,
                Expected::Flow(LoopFlow::Completed),
            ),
            (
                "break",
                run_break as RunChildrenFn,
                Expected::Flow(LoopFlow::Break),
            ),
            (
                "continue",
                run_continue as RunChildrenFn,
                Expected::Flow(LoopFlow::Continue),
            ),
            ("stopped", run_stopped as RunChildrenFn, Expected::Stopped),
            (
                "failed",
                run_failed as RunChildrenFn,
                Expected::Failed("boom"),
            ),
        ];

        for (name, run_children, expected) in cases {
            let mut backend = RecordingBackend::default();
            let mut exec = Executor::new(&mut backend);
            let mut macro_ = Macro::new("t", 0, vec![]);
            let actual = run_loop_children(&mut exec, &[], &mut macro_, run_children);

            match expected {
                Expected::Flow(expected) => {
                    assert_eq!(actual.unwrap(), expected, "{name}");
                }
                Expected::Stopped => {
                    assert!(
                        matches!(actual, Err(ExecError::Flow(FlowSignal::Stopped))),
                        "{name}: {actual:?}"
                    );
                }
                Expected::Failed(expected) => match actual {
                    Err(ExecError::Message(message)) => assert_eq!(message, expected, "{name}"),
                    other => panic!("{name}: expected failure, got {other:?}"),
                },
            }
        }
    }
}
