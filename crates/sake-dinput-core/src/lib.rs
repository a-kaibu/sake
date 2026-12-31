//! DirectInput の装置の状態と規則。ゲストの状態もホストも持たない。
//!
//! 規則は Windows 実機の出力 (guest/dinput8.golden・guest/dinputfg.golden) で確かめる。

#[cfg(flux)]
extern crate flux_core;

pub mod appdata;
pub mod cases;
pub mod create;
pub mod device;
pub mod handlers;
pub mod ids;
pub mod object;
#[cfg(kani)]
mod proofs;
