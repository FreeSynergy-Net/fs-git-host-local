//! Rows only (feature `kit`): the two seams of the act rows, the seconds of a push and a function that runs between the read of the
//! remote's head and the push. No production composition enables the feature.
//!
//! Pattern: Test seam (builder methods on the production type, compiled only for the rows).

use crate::acts::LocalActs;

impl LocalActs {
    /// Rows only: the seconds a PUSH may take (0 ends it at once; the reads keep their limit).
    #[cfg(feature = "kit")]
    #[must_use]
    pub fn with_push_seconds(mut self, seconds: u64) -> Self {
        self.push_seconds = seconds;
        self
    }

    /// Rows only: a function that runs after the head of the remote was read and before the push.
    #[cfg(feature = "kit")]
    #[must_use]
    pub fn with_between(mut self, between: Box<dyn Fn() + Send + Sync>) -> Self {
        self.between = Some(between);
        self
    }
}
