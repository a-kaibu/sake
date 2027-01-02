//! shell32 の計算。
//!
//! この crate は `sake` を引かない。処理の関数はゲストのメモリとファイルを [`shell::Shell`] から借りるので、
//! 試験はゲストを動かさずに済む。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod appid;
pub mod argv;
pub mod browse;
pub mod cases;
pub mod change;
pub mod com;
pub mod dropfiles;
pub mod execute;
pub mod extract;
pub mod fileinfo;
pub mod fileop;
pub mod folders;
pub mod item;
pub mod itemlist;
pub mod mkdir;
pub mod notify;
pub mod objects;
pub mod prepare;
pub mod shell;
pub mod store;
pub mod sysicons;

/// 単位の列が、大文字小文字を区別せず ASCII の `word` か。
pub(crate) fn is_word(units: &[u16], word: &str) -> bool {
    units.len() == word.len() && units.iter().zip(word.bytes()).all(|(&found, byte)| u8::try_from(found).is_ok_and(|found| found.eq_ignore_ascii_case(&byte)))
}
