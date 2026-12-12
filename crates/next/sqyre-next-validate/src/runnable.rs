//! [`RunnableMacro`]: a macro that passed [`validate_macro`].

use std::ops::Deref;
use std::sync::Arc;

use sqyre_next_domain::Macro;

use crate::{validate_macro, Result};

/// A macro that passed [`validate_macro`], the one gate every run goes
/// through.
///
/// Only [`RunnableMacro::check`] builds one, and it is read-only, so a
/// `RunnableMacro` always holds the macro as it was checked. A clone shares
/// the macro. Sub-macro cycles and depth are not checked here: they depend on
/// which macros a run can look up, so the run checks them.
///
/// It cannot be built around an unchecked macro:
///
/// ```compile_fail
/// # use std::sync::Arc;
/// # use sqyre_next_domain::Macro;
/// # use sqyre_next_validate::RunnableMacro;
/// let runnable = RunnableMacro(Arc::new(Macro::new("m", 0, Vec::new())));
/// ```
///
/// nor changed after its check:
///
/// ```compile_fail
/// # use sqyre_next_domain::Macro;
/// # use sqyre_next_validate::RunnableMacro;
/// let mut runnable = RunnableMacro::check(&Macro::new("m", 0, Vec::new())).unwrap();
/// runnable.global_delay = -1;
/// ```
#[derive(Debug, Clone)]
pub struct RunnableMacro(Arc<Macro>);

impl RunnableMacro {
    /// `macro_`, if it passes [`validate_macro`].
    pub fn check(macro_: &Macro) -> Result<Self> {
        validate_macro(macro_)?;
        Ok(Self(Arc::new(macro_.clone())))
    }
}

impl Deref for RunnableMacro {
    type Target = Macro;

    fn deref(&self) -> &Macro {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ValidateError;
    use sqyre_next_domain::Bounded;

    #[test]
    fn a_macro_that_passes_validation_is_runnable_as_checked() {
        let macro_ = Macro::new("macro", 0, Vec::new());
        let runnable = RunnableMacro::check(&macro_).expect("a valid macro");
        assert_eq!(*runnable, macro_);
    }

    #[test]
    fn a_macro_that_fails_validation_is_refused_with_its_error() {
        let mut macro_ = Macro::new("macro", 0, Vec::new());
        macro_.global_delay = Bounded::MACRO_DELAY.max as i32 + 1;
        assert!(matches!(
            RunnableMacro::check(&macro_),
            Err(ValidateError::MacroDelayOutOfRange { .. })
        ));
    }

    #[test]
    fn a_clone_shares_the_checked_macro() {
        let runnable = RunnableMacro::check(&Macro::new("macro", 0, Vec::new())).unwrap();
        let clone = runnable.clone();
        assert!(std::ptr::eq(&*runnable, &*clone));
    }
}
