//! hid (人が触る装置) の関数。

mod guid;

/// hid の状態 (プロセスの [`crate::win::Windows`] の一部)。hid の関数は決まった GUID を答えるだけで、自分の状態を持たないことを、
/// 空の型で表す。
#[derive(Debug, Default)]
pub struct Hid;

impl crate::win::ctx::DllState for Hid {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.hid, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.hid
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Hid`] の [`crate::win::api::Dll::tables`])。win/hid/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &guid::APIS,
];
