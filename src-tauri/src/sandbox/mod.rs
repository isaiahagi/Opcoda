//! The model's file system: path confinement, file operations and undo.

mod changes;
pub mod ops;
mod paths;

pub use changes::{undo, Backups, Change, ChangeKind};
pub use paths::{is_device_name, Sandbox};

#[cfg(test)]
mod tests;
