//! comctl32 の、ゲストにも実行にも触れない計算。

pub mod cases;
pub mod comboex;
pub mod flat;
pub mod imagelist;
pub mod init;
pub mod layout;
pub mod mouse;
pub mod outside;
pub mod pixels;
pub mod rebar;
pub mod scaledown;
pub mod sheet;
pub mod status;
pub mod stream;
pub mod subclass;
pub mod sysart;
pub mod toolbar;
pub mod tree;
pub mod tooltip;

#[cfg(flux)]
extern crate flux_core;

#[cfg(kani)]
mod proofs;
pub mod version;
