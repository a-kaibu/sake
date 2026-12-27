//! OS の人格 (Windows・Linux・Mac) に依らない土台: ホストの口の契約、実行器の契約、障害。

#[cfg(flux)]
extern crate flux_core;

mod cases;
pub mod end;
pub mod exec;
pub mod host;
