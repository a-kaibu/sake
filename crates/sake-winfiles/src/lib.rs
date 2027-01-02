//! OS Personality に共通するサービス。

pub use sake_kernel32_core::files::attributes;
pub mod changing;
pub mod directories;
pub mod duplicating;
pub mod files;
pub mod finalpath;
pub mod hfile;
pub mod info;
pub mod locking;
pub mod longname;
pub mod looking;
pub mod marking;
pub mod path;
pub mod opening;
pub mod pipes;
pub mod profile;
pub mod protection;
pub mod readwrite;
pub mod releasing;
pub mod relocating;
pub mod resupdate;
pub mod rework;
pub mod searching;
pub mod searchpath;
pub mod securing;
pub mod seek;
pub mod spelled;
pub mod stamps;
pub mod tempnaming;
pub mod transferring;
pub mod truncating;
#[cfg(test)]
mod testing;
pub mod volume;
pub mod watches;
pub mod watching;
pub mod whole;
