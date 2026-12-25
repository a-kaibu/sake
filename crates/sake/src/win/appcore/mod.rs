//! kernel.appcore (アプリのモデル) の関数。

pub mod cases;
pub(super) mod policy;

/// kernel.appcore の状態 (プロセスの [`crate::win::Windows`] の一部)。kernel.appcore の関数は自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Appcore;

/// この DLL の関数の表 ([`crate::win::api::Dll::Appcore`] の [`crate::win::api::Dll::tables`])。win/appcore/ の下の `static APIS` を全て並べる。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &policy::APIS,
];
