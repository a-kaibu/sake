//! msvfw32 (Video for Windows の DrawDib) の関数と、その状態。

use sake::win::gdi32::Gdi;
use sake_save::Save;
use std::collections::BTreeSet;

pub mod cases;
pub(super) mod drawdib;
mod needs;

/// msvfw32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Msvfw32 {
    /// 開いている HDRAWDIB。
    #[save(1)]
    pub(crate) open: BTreeSet<u32>,
    /// 最後に作った HDRAWDIB の番号 (同じ値を二度使わない)。
    #[save(2)]
    pub(crate) made: u32,
}

sake::win::leaf::leaf!(Msvfw32, Msvfw32, over Gdi);

/// この DLL の関数の表。src/msvfw32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &drawdib::APIS,
];

impl sake::win::ctx::SetsLastError for Msvfw32 {}
