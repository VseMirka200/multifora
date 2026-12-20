//! Правила для очереди, панелей операций и фоновых исполнителей.
#![forbid(unsafe_code)]

pub mod files;
pub mod operations;
pub mod queue;
pub mod rename;
pub mod settings;
pub mod unicode;

pub use files::formats;
pub use operations::merge;
pub use rename::{
    plan as rename_plan,
    templates::{self, library as template_library},
};
