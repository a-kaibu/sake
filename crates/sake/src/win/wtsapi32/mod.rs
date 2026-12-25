//! wtsapi32 (端末のセッション) の関数と、その状態。

pub mod cases;
mod needs;
pub(super) mod session;

use std::collections::BTreeMap;

use crate::win::user32::Hwnd;

/// wtsapi32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Wtsapi32 {
    /// セッションの通知を受けるウィンドウの登録。登録の無いウィンドウは入れない。ハンドルは使い回さないので、壊した
    /// ウィンドウの登録が別のウィンドウのものになることはない。
    registered: BTreeMap<Hwnd, session::Registration>,
}

impl crate::win::ctx::DllState for Wtsapi32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.wtsapi32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.wtsapi32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Wtsapi32`] の [`crate::win::api::Dll::tables`])。win/wtsapi32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &session::APIS,
];

impl crate::win::ctx::SetsLastError for Wtsapi32 {}
