//! コンパイルした nib の読み込み。
//!
//! `ibtool` が作る NIBArchive の形のバイト列から、オブジェクトの並びと、それぞれのクラスの名前と欄を
//! 読む純粋な計算。形は komodaru/kikizake の mac/objc/ の記録 (本物の macOS 26 の `ibtool` の出力) に
//! 合わせる。頭は `NIBArchive`、版の二つの数、オブジェクト・鍵・値・クラスの名前のそれぞれの数と位置。
//! どの番号も読むときに範囲を確かめるので、読めた [`Archive`] の中の番号は必ず当たる。
//!
//! [`Interface::read`] は、そのうち窓・部品・メニュー・接続を取り出す。AppKit のオブジェクトを作ることは
//! 呼ぶ側が行う。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

mod archive;
mod frame;
mod interface;
mod read;
mod reader;
mod value;

#[cfg(test)]
mod tests;

pub use crate::archive::{Archive, Built, Object, Reference, Value};
pub use crate::interface::{Connection, Interface, Item, Kind, Menu, MenuItem, Rect, Style, View, Window};
pub use crate::read::Unread;
pub use crate::reader::Broken;
