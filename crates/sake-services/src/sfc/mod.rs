//! sfc (システムのファイルの保護) の関数。

use sake_save::Save;

pub mod cases;
mod needs;
pub(super) mod protect;

/// sfc の状態 (プロセスごと。`sake_windows::leaves` が持つ)。sfc の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Sfc;

sake::win::leaf::leaf!(Sfc, Sfc);

/// この DLL の関数の表。src/sfc/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &protect::APIS,
];

impl sake::win::ctx::SetsLastError for Sfc {}
