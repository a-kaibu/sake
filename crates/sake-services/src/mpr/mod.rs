//! mpr の関数。

use sake_save::Save;

pub mod cases;
pub(super) mod network;

/// mpr の状態 (プロセスごと。`sake_windows::leaves` が持つ)。mpr の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Mpr;

sake::win::leaf::leaf!(Mpr, Mpr);

/// この DLL の関数の表。src/mpr/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &network::APIS,
];

impl sake::win::ctx::SetsLastError for Mpr {}
