//! psapi の関数。

pub mod cases;
mod modules;
mod needs;

/// psapi の状態 (プロセスの [`crate::win::Windows`] の一部)。読み込んだ DLL は kernel32 とプロセスの核が持つので自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Psapi;

crate::win::leaf::leaf!(Psapi, Psapi);

/// この DLL の関数の表。win/psapi/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &modules::APIS,
];

impl crate::win::ctx::SetsLastError for Psapi {}
