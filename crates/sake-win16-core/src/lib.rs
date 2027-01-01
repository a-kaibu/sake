//! 16 ビットの Windows (3.x) のタスクの状態と計算。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`system`] | プログラムから見たシステムとタスク、16 ビットと 32 ビットの呼び合いの段 |
//! | [`segment`] | セレクターをセグメントのレジスタへ読み込む |
//! | [`blocks`] | 大域ヒープの塊 |
//! | [`resources`] | 資源の形の変換と、読み込んだ資源の数え |
//! | [`program`] | 実行ファイルの読み取りと、メモリへの並べ方、最初のタスク |
//! | [`stack`] | 二つの幅のスタックへ積む引数と写しの置き場所 |
//! | [`records`] | 32 ビットの関数が書いた構造体の、16 ビットの形 |
//!
//! ゲストのメモリの読み書きと、関数を呼ぶ順は、使う側 (sake と sake-wow) が行う。

#[cfg(flux)]
extern crate flux_core;

pub mod blocks;
pub mod cases;
pub mod local;
pub mod menu;
pub mod program;
pub mod records;
pub mod resources;
pub mod segment;
pub mod stack;
pub mod system;
pub mod tabs;
