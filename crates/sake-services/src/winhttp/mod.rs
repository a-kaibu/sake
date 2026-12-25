//! winhttp の関数。

use sake_save::Save;

pub mod cases;
mod proxy;

/// winhttp の状態 (プロセスごと。`sake_windows::leaves` が持つ)。プロキシの設定は始めの設定から変わらないので自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Winhttp;

sake::win::leaf::leaf!(Winhttp, Winhttp);

/// この DLL の関数の表。src/winhttp/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &proxy::APIS,
];

impl sake::win::ctx::SetsLastError for Winhttp {}
