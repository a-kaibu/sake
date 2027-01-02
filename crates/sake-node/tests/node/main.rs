//! Node (V8) のホストの縦断試験: sake_node.wasm を node/run.mjs で動かし、試験のゲストを
//! 翻訳したブロック (V8) と参照実行器の両方で実行する。出力・終了コード・命令の数が互いに
//! 等しく、縦断シナリオは Windows 実機の出力 (`guest/headless.golden`) と同じであることを
//! 確かめる。
//!
//! sake_node.wasm は試験が今のソースから作り直す (`cargo build -p sake-node --target wasm32-unknown-unknown --release`。
//! `sake-ci test` が先に作っていれば何もしない)。変異試験 (cargo-mutants) は変えたソースの写しで試験を走らせるので、
//! 試験が作らないと変異を入れる前の wasm を動かしてしまい、sake-node の変異を捕まえられない。

#[cfg(test)]
#[path = "../common/mod.rs"]
mod common;

#[cfg(test)]
mod tools;
#[cfg(test)]
mod saving;
#[cfg(test)]
mod blocks;
mod cached;
#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod scenes;
#[cfg(test)]
mod tracing;
#[cfg(test)]
mod running;
