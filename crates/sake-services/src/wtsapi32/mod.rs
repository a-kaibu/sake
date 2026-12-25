//! wtsapi32 (端末のセッション) の関数と、その状態。

pub mod cases;
mod needs;
mod session;

use std::collections::BTreeMap;

use sake::win::user32::Hwnd;

/// wtsapi32 の状態。
#[derive(Debug, Default)]
pub struct Wtsapi32 {
    /// セッションの通知を受けるウィンドウの登録。登録の無いウィンドウは入れない。ハンドルは使い回さないので、壊した
    /// ウィンドウの登録が別のウィンドウのものになることはない。
    registered: BTreeMap<Hwnd, session::Registration>,
}

sake::win::leaf::leaf!(Wtsapi32, Wtsapi32);

/// この DLL の関数の表。src/wtsapi32/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &session::APIS,
];

impl sake::win::ctx::SetsLastError for Wtsapi32 {}
