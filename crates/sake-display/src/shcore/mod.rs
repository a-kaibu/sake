//! shcore (画面の DPI) の関数。

use sake_save::Save;

pub mod cases;
mod dpi;

/// shcore の状態 (プロセスごと。`sake_windows::leaves` が持つ)。DPI はプロセスごとに変わらないので自分の状態を持たず、触れるのは
/// プロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Shcore;

sake::win::leaf::leaf!(Shcore, Shcore);

/// この DLL の関数の表。src/shcore/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &dpi::APIS,
];
