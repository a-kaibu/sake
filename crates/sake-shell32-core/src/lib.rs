//! shell32 の計算。
//!
//! この crate は `sake` を引かない。ゲストのメモリもファイルも名指せないので、試験はゲストを動かさずに済む。ゲストの引数を読み、
//! ディレクトリを作るのは `sake-services` の shell32 である。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod argv;
pub mod browse;
pub mod change;
pub mod dropfiles;
pub mod execute;
pub mod extract;
pub mod fileinfo;
pub mod fileop;
pub mod folders;
pub mod item;
pub mod itemlist;
pub mod mkdir;
pub mod objects;
pub mod store;
pub mod sysicons;

/// 単位の列が、大文字小文字を区別せず ASCII の `word` か。
pub(crate) fn is_word(units: &[u16], word: &str) -> bool {
    units.len() == word.len() && units.iter().zip(word.bytes()).all(|(&found, byte)| u8::try_from(found).is_ok_and(|found| found.eq_ignore_ascii_case(&byte)))
}
