//! wtsapi32 (端末のセッション) の関数と、その状態。

pub mod cases;
mod needs;
mod query;
mod session;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_kernel32_core::sessions::Server;
use sake_ordered::BTreeMap;

use sake::win::args::Hwnd;

/// wtsapi32 の状態。
#[derive(Debug, Default, Save)]
pub struct Wtsapi32 {
    /// セッションの通知を受けるウィンドウの登録。登録の無いウィンドウは入れない。ハンドルは使い回さないので、壊した
    /// ウィンドウの登録が別のウィンドウのものになることはない。
    #[save(1)]
    registered: BTreeMap<Hwnd, session::Registration>,
    /// `WTSOpenServer` で開いて閉じていないハンドル (ヒープのブロックの番地) と相手。
    #[save(2, absent = BTreeMap::new())]
    servers: BTreeMap<u32, Server>,
}

sake::win::leaf::leaf!(Wtsapi32, Wtsapi32, over Desk);

/// この DLL の関数の表。src/wtsapi32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &query::APIS,
    &session::APIS,
];

impl sake::win::ctx::SetsLastError for Wtsapi32 {}
