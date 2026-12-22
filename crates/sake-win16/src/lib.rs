//! 16 ビットの Windows (3.x) の実行ファイルの読み取り。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`api`] | Windows 3.1 のシステムの DLL の API の番号と名前 |
//! | [`fixup`] | 再配置の書き込み |
//! | [`link`] | セレクターと import の番地での結び付けと、外へ見せる関数の頭の書き換え |
//! | [`ne`] | NE 形式の実行ファイルと DLL の解析 (セグメント・再配置・入口・名前・資源) |
//! | [`selector`] | セレクターの表 |
//!
//! ここはバイト列と表だけを見る。メモリの確保と、import した名前の番地を決めるのは、読んだ [`ne::Image`] を
//! 受け取る側が行う。

#[cfg(flux)]
extern crate flux_core;

pub mod api;
mod cursor;
pub mod fixup;
pub mod link;
pub mod ne;
pub mod selector;
