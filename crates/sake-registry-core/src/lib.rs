//! レジストリ (advapi32 の `RegOpenKeyExA`・`RegQueryValueExA`・`RegEnumKeyExA` と、その仲間)。W 版 (guest/regw.golden) は同じキーの木を使う。
//!
//! sake のレジストリはプロセスごとに初めの形から始まる (毎回はじめて動かす利用者の Windows)。初めの形は CI の Windows 実機
//! (guest/registry.golden) で測った:
//!
//! - HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE (32 ビットのプロセスから見たもの) の Software の下には、Windows や入れたソフトの会社の
//!   キーがある ([`machine`]、CI の実機で見えたものの和)。その中身は測っていないので、開くことはできても、その下を開く・値を
//!   読み書きする・並べると扱わない。並びは実機でも動かすたびに変わる (Mozilla が増えた) ので、Software の下を並べることも扱わない。
//! - それ以外の会社の名前 (Borland など) のキーは無い (ERROR_FILE_NOT_FOUND)。ゲストが作ったキーは中身を全て知っている。
//! - キーと値の名前は UTF-16 で持ち、大文字と小文字を区別しない。子のキーは大文字にした名前の順に並ぶ。
//! - 文字列の値 (REG_SZ) は UTF-16 で持つ。A 版の読み出しは、入れ物が UTF-16 (0 で終わらせた) の大きさ以上なら、そこへ UTF-16 を
//!   書いてからその場で ANSI へ変えるので、ANSI の後ろに UTF-16 の残りが見える。足りなければ ANSI だけを書く。
//!
//! 関数の値はエラーの番号 (0 が成功) で、最後のエラーは変えない。
//!
//! この crate は `sake` を引かない。木 ([`tree`])・初めの形 ([`machine`])・名前の読み方 ([`names`]) の上に、関数が借りるもの ([`keys`]) を
//! 置き、関数ごとの処理を並べる。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

mod answers;
pub mod cases;
mod class;
mod classes;
pub mod create;
pub mod delete;
pub mod get;
pub mod info;
pub mod keys;
pub mod listing;
pub mod machine;
mod names;
pub mod open;
pub mod pending;
#[cfg(kani)]
mod proofs;
mod regget;
#[cfg(test)]
mod testing;
mod tree;
pub mod values;
mod view;

pub use tree::Registry;
