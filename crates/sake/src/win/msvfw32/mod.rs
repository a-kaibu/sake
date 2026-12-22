//! msvfw32 (Video for Windows の DrawDib) の関数と、その状態。

use std::collections::BTreeSet;

pub mod cases;
pub(super) mod drawdib;
mod needs;

/// msvfw32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Msvfw32 {
    /// 開いている HDRAWDIB。
    pub(in crate::win) open: BTreeSet<u32>,
    /// 最後に作った HDRAWDIB の番号 (同じ値を二度使わない)。
    pub(in crate::win) made: u32,
}

impl crate::win::ctx::DllState for Msvfw32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.msvfw32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.msvfw32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Msvfw32`] の [`crate::win::api::Dll::tables`])。win/msvfw32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &drawdib::APIS,
];

impl crate::win::ctx::SetsLastError for Msvfw32 {}
