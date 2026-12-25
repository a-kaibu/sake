//! sfc (システムのファイルの保護) の関数。

pub mod cases;
mod needs;
pub(super) mod protect;

/// sfc の状態 (プロセスの [`crate::win::Windows`] の一部)。sfc の関数は自分の状態を持たず、触れるのはプロセスの核と
/// 他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Sfc;

/// この DLL の関数の表 ([`crate::win::api::Dll::Sfc`] の [`crate::win::api::Dll::tables`])。win/sfc/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &protect::APIS,
];

impl crate::win::ctx::SetsLastError for Sfc {}
