//! How a [`Motion`] travels, as the desktop backends' move math reads it.

use sqyre_next_ports::Motion;

/// Mouse move options.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MovePlan {
    pub smooth: bool,
    #[cfg(any(test, target_os = "linux"))]
    pub low: f64,
    #[cfg(any(test, target_os = "linux"))]
    pub high: f64,
    pub delay_ms: i32,
}

impl MovePlan {
    pub(crate) fn of(motion: Motion) -> Self {
        match motion {
            Motion::Jump => Self {
                smooth: false,
                #[cfg(any(test, target_os = "linux"))]
                low: 0.0,
                #[cfg(any(test, target_os = "linux"))]
                high: 0.0,
                delay_ms: 0,
            },
            Motion::Smooth {
                low,
                high,
                step_delay_ms,
            } => {
                #[cfg(not(any(test, target_os = "linux")))]
                let _ = (low, high);
                Self {
                    smooth: true,
                    #[cfg(any(test, target_os = "linux"))]
                    low,
                    #[cfg(any(test, target_os = "linux"))]
                    high,
                    delay_ms: i32::try_from(step_delay_ms).unwrap_or(i32::MAX),
                }
            }
        }
    }
}

pub(crate) fn cause(
    e: impl std::error::Error + Send + Sync + 'static,
) -> sqyre_next_ports::BackendCause {
    std::sync::Arc::new(e)
}

pub(crate) fn backend(
    op: &'static str,
    e: impl std::error::Error + Send + Sync + 'static,
) -> sqyre_next_ports::InputError {
    sqyre_next_ports::InputError::Backend {
        op,
        source: cause(e),
    }
}
