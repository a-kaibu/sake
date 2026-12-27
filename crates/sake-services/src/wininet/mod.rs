//! wininet の関数。

use sake_save::Save;

pub mod cases;
mod url;

/// wininet の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Wininet {
    /// InternetCrackUrl がフラグのあるときにポインタを返す入れ物の番地と大きさ。
    #[save(1)]
    scratch: Option<(u32, u32)>,
}

sake::win::leaf::leaf!(Wininet, Wininet);

/// この DLL の関数の表。src/wininet/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[&url::APIS];

impl sake::win::ctx::SetsLastError for Wininet {}
