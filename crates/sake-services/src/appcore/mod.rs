//! kernel.appcore (アプリのモデル) の関数。

pub mod cases;
pub(super) mod policy;

/// kernel.appcore の状態 (プロセスごと。`sake_windows::leaves` が持つ)。kernel.appcore の関数は自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Appcore;

sake::win::leaf::leaf!(Appcore, Appcore);

/// この DLL の関数の表。src/appcore/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &policy::APIS,
];
