//! usp10 (Uniscribe) の関数と、その状態。

mod cache;
pub mod cases;
mod digits;
mod itemize;
mod justify;
mod memory;
mod needs;
mod position;
#[cfg(kani)]
mod proofs;
mod script;
mod shape;
mod strings;
mod output;

use sake_gdi32::Gdi;
use sake_save::Save;
use sake_ordered::BTreeMap;

use sake_gdi32::text::measured::MeasuredFont;

/// usp10 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Usp10 {
    /// 文字の種類の表と SCRIPT_CACHE を置いた領域の先頭 (最初に要ったときに確保する)。
    #[save(1)]
    tables: Option<u32>,
    /// 前の版の保存の SCRIPT_CACHE (測ったフォントだけを覚える)。使うときに `caches` へ移す。
    #[save(2)]
    measured: BTreeMap<u32, &'static MeasuredFont>,
    /// ゲストに渡した SCRIPT_CACHE (領域の中の区画の番地) から、覚えているものへ。
    #[save(3, absent = BTreeMap::new())]
    caches: BTreeMap<u32, cache::Cache>,
    /// ゲストに渡した SCRIPT_STRING_ANALYSIS (ヒープのブロックの番地) から、測った文字列へ。
    #[save(4, absent = BTreeMap::new())]
    strings: BTreeMap<u32, strings::Analysed>,
}

sake::win::leaf::leaf!(Usp10, Usp10, over Gdi);

/// この DLL の関数の表。src/usp10/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &cache::APIS,
    &digits::APIS,
    &itemize::APIS,
    &justify::APIS,
    &position::APIS,
    &script::APIS,
    &shape::APIS,
    &strings::APIS,
    &output::APIS,
];

impl sake::win::ctx::SetsLastError for Usp10 {}
