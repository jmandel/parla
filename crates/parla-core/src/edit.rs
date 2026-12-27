//! Editing a recording by steps that are plain data: the document keeps the opened recording and the steps, and
//! [`Edited`] makes the result.
// The negated form refuses NaN too.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod follow;
mod history;
mod operations;
mod steps;
pub use follow::{concatenate, extract_part, follow, follow_time, Lost};
pub use history::{Edited, History, Missing, Recordings};
pub use operations::intensity;
pub use steps::*;
