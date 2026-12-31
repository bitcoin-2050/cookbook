//! What to say of a node that gives nothing: it may start again in a minute, or lie for ever.

#![allow(dead_code, reason = "each program takes what it needs")]

/// So many calls in a row, half a minute, are no longer an accident.
const CALLS_IN_A_ROW: u32 = 6;

/// The calls to a node that brought nothing, one after the other.
#[derive(Default)]
pub struct EmptyCalls {
    in_a_row: u32,
}

impl EmptyCalls {
    /// The node gave something good.
    pub fn forget(&mut self) {
        self.in_a_row = 0;
    }

    /// What to do now, after one more.
    pub fn advice(&mut self) -> &'static str {
        self.in_a_row = self.in_a_row.saturating_add(1);
        if self.in_a_row < CALLS_IN_A_ROW {
            "calling again"
        } else {
            "calling again. This node gives nothing good: call another one"
        }
    }
}
