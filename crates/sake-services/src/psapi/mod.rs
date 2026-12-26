//! psapi の関数。

use sake_save::Save;

pub mod cases;
mod memory;
mod modules;
mod needs;

/// psapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。読み込んだ DLL は kernel32 とプロセスの核が持つので自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Psapi;

sake::win::leaf::leaf!(Psapi, Psapi);

/// この DLL の関数の表。src/psapi/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &memory::APIS,
    &modules::APIS,
];

impl sake::win::ctx::SetsLastError for Psapi {}
