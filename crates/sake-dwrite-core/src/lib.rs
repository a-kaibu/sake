//! DirectWrite の計算: 文字の分類、文字のまとまり、行分け、右から読む並び、行の位置。
//!
//! この crate は `sake` を引かない。ゲストのメモリも書体のファイルも名指せず、受けた値から答えを作るだけなので、試験はゲストを
//! 動かさずに済む。ゲストの引数を読み、答えを書き戻すのは `sake-dwrite` である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod analysis;
pub mod breaks;
pub mod cases;
pub mod collections;
pub mod color;
pub mod compose;
pub mod compositions;
pub mod drawing;
pub mod faces;
pub mod fallback;
pub mod factory;
pub mod file;
pub mod first;
pub mod fonts;
pub mod format;
pub mod gdi;
pub mod giving;
pub mod grains;
pub mod groups;
pub mod hit;
pub mod ink;
pub mod interop;
pub mod justify;
pub mod layout;
pub mod levels;
pub mod locales;
pub mod mapping;
pub mod marks;
pub mod matching;
pub mod measure;
pub mod measuring;
pub mod newer;
pub mod outline;
pub mod over;
pub mod place;
pub mod real;
pub mod rendering;
pub mod scripts;
pub mod simulate;
pub mod shaping;
pub mod sign;
pub mod shelf;
pub mod snap;
pub mod sorting;
pub mod spans;
pub mod strings;
pub mod tags;
pub mod touching;
pub mod trim;
pub mod typeset;
pub mod units;
pub mod unknown;
pub mod wrap;

#[cfg(kani)]
pub mod proofs;
