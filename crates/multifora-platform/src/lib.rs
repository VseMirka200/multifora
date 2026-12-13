//! Native, no-overwrite file publication and transactional rename execution.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod filesystem;
pub mod metadata;
pub mod paths;
pub mod rename;

mod native_move;
