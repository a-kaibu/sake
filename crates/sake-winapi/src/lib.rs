//! Windows の関数の処理が使う型: 引数 ([`args`]・[`portable`])、エラー ([`error`])、ゲストのメモリの口 ([`guest`])、答えと一手 ([`step`])。
//!
//! 処理の関数は、状態の借用と引数を受けて答えを返すだけの関数で、各 DLL の純粋な crate に置く。ゲストの手続きを呼ぶ・待つなど、
//! 関数の中で済まないことは、頼み ([`step::Ask`]) と続きの値にして返す。頼みを運ぶのは `sake::win::step` 一つだけである。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod device;
pub mod adapters;
pub mod alloc;
pub mod args;
pub mod bstr;
pub mod cases;
pub mod dllversion;
pub mod encoding;
pub mod error;
pub mod exception;
pub mod guest;
pub mod invoke;
pub mod portable;
pub mod security;
pub mod step;
pub mod text;
pub mod wait;
pub mod word;
