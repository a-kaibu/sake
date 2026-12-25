//! hid (人が触る装置) の関数。

use sake_save::Save;

mod guid;

/// hid の状態 (プロセスごと。`sake_windows::leaves` が持つ)。hid の関数は決まった GUID を答えるだけで、自分の状態を持たないことを、
/// 空の型で表す。
#[derive(Debug, Default, Save)]
pub struct Hid;

sake::win::leaf::leaf!(Hid, Hid);

/// この DLL の関数の表。src/hid/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &guid::APIS,
];
