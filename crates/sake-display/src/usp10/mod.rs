//! usp10 (Uniscribe) の関数と、その状態。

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
    /// ゲストに渡した SCRIPT_CACHE (領域の中の区画の番地) から、作ったときのフォントへ。
    #[save(2)]
    caches: BTreeMap<u32, &'static MeasuredFont>,
}

sake::win::leaf::leaf!(Usp10, Usp10, over Gdi);

/// この DLL の関数の表。src/usp10/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &digits::APIS,
    &itemize::APIS,
    &justify::APIS,
    &position::APIS,
    &script::APIS,
];

impl sake::win::ctx::SetsLastError for Usp10 {}
