//! OS Personality に共通するサービス。

pub use sake_kernel32_core::files::attributes;
pub mod directories;
pub mod files;
pub mod locking;
pub mod longname;
pub mod path;
pub mod pipes;
pub mod stamps;
pub mod volume;
pub mod watches;
