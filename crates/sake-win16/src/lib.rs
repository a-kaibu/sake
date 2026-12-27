//! 16 ビットの Windows (3.x) の実行ファイルの読み取り。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`api`] | Windows 3.1 のシステムの DLL の API の番号と名前 |
//! | [`far`] | far ポインターとスタックの計算 |
//! | [`fixup`] | 再配置の書き込み |
//! | [`global`] | 大域ヒープの塊の大きさとハンドル |
//! | [`heap`] | 局所ヒープの塊とハンドル |
//! | [`layout`] | 16 ビットと 32 ビットで欄の幅だけが違う構造体 |
//! | [`link`] | セレクターと import の番地での結び付けと、外へ見せる関数の頭の書き換え |
//! | [`longs`] | Get/SetWindowLong の番号と、ゲートの入口の位置 |
//! | [`math`] | 16 ビットの API の計算 |
//! | [`message`] | ウィンドウメッセージの引数の、16 ビットと 32 ビットの形 |
//! | [`names`] | 32 ビットのハンドルとモジュールの、16 ビットの番号 |
//! | [`ne`] | NE 形式の実行ファイルと DLL の解析 (セグメント・再配置・入口・名前・資源) |
//! | [`selector`] | セレクターの表 |
//!
//! ここはバイト列と表だけを見る。メモリの確保と読み書き、import した名前の番地を決めるのは、使う側が行う。

#[cfg(flux)]
extern crate flux_core;

pub mod api;
mod cursor;
pub mod dialog;
pub mod far;
pub mod fixup;
pub mod global;
pub mod heap;
pub mod layout;
pub mod link;
pub mod longs;
pub mod math;
pub mod menu;
pub mod message;
pub mod module;
pub mod names;
pub mod ne;
pub mod registers;
pub mod selector;
#[cfg(test)]
mod testing;
