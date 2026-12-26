//! x64 の Windows だけにある計算。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`call`] | 64 ビットの呼び出しを、32 ビットの stdcall の呼び出しにする |
//! | [`context`] | 例外の CONTEXT の像と、スタックの下の置き場所 |
//! | [`listing`] | x64 から呼べる関数の表の行を読む |
//! | [`types`] | Win32 の関数の引数と構造体の、32 ビットと 64 ビットでの形と、その間の写し |
//! | [`unwind`] | 関数の表 (.pdata) と巻き戻しの情報 (.xdata) から、呼び出し元の状態を求める |
//!
//! ここは値と、使う側が貸すメモリの読み取りだけを見る。

#[cfg(flux)]
extern crate flux_core;

pub mod call;
pub mod context;
pub mod listing;
pub mod message;
pub mod types;
pub mod unwind;
