//! shcore (画面の DPI) の関数。

pub mod cases;
mod dpi;

/// shcore の状態 (プロセスの [`crate::win::Windows`] の一部)。DPI はプロセスごとに変わらないので自分の状態を持たず、触れるのは
/// プロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Shcore;

crate::win::leaf::leaf!(Shcore, Shcore);

/// この DLL の関数の表。win/shcore/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &dpi::APIS,
];
