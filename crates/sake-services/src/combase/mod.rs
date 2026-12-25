//! combase (Windows Runtime の初期化) の関数。

use sake_save::Save;

pub mod cases;
mod needs;
mod runtime;

/// combase の状態 (プロセスごと。`sake_windows::leaves` が持つ)。初期化の回数は ole32 の CoInitialize と同じものを数えるので
/// 自分の状態を持たず、触れるのはプロセスの核と他の DLL への口 (`needs.rs`) だけであることを、空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Combase;

sake::win::leaf::leaf!(Combase, Combase);

/// この DLL の関数の表。src/combase/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &runtime::APIS,
];

impl sake::win::ctx::SetsLastError for Combase {}
