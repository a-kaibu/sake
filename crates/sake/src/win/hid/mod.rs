//! hid (人が触る装置) の関数。

mod guid;

/// hid の状態 (プロセスの [`crate::win::Windows`] の一部)。hid の関数は決まった GUID を答えるだけで、自分の状態を持たないことを、
/// 空の型で表す。
#[derive(Debug, Default)]
pub struct Hid;

crate::win::leaf::leaf!(Hid, Hid);

/// この DLL の関数の表。win/hid/ の下の `static APIS` を全て並べる。
static TABLES: [&[crate::win::api::Api]; 1] = [
    &guid::APIS,
];
