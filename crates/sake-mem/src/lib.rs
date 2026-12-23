//! sake のゲストのメモリ: 番地の型 ([`guest`])、書くまでの写し ([`copies`])、内容とアクセスの経路 ([`mem`])、その上で参照実行器を
//! 動かす口 ([`run`])。
//!
//! sake から分けてあるのは、命令ごとに通る所だけを最適化して作るためである。PR の試験は、作り直す時間を短くするために sake を
//! 最適化せずに作る (scripts/ci/test.sh)。ジェネリックな `sake_cpu::exec::run` は呼ぶ crate の最適化で作られるので、
//! [`run`] が [`mem::Memory`] についてここで一度だけ作り、sake はそれを呼ぶ。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod copies;
pub mod guest;
pub mod mem;
pub mod run;
