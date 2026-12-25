//! usp10 (Uniscribe) の関数と、その状態。

pub mod cases;
mod needs;
#[cfg(kani)]
mod proofs;
mod script;

use std::collections::BTreeMap;

use crate::win::gdi32::text::measured::MeasuredFont;

/// usp10 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Usp10 {
    /// 文字の種類の表と SCRIPT_CACHE を置いた領域の先頭 (最初に要ったときに確保する)。
    tables: Option<u32>,
    /// ゲストに渡した SCRIPT_CACHE (領域の中の区画の番地) から、作ったときのフォントへ。
    caches: BTreeMap<u32, &'static MeasuredFont>,
}

impl crate::win::ctx::DllState for Usp10 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.usp10, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.usp10
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Usp10`] の [`crate::win::api::Dll::tables`])。win/usp10/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &script::APIS,
];

impl crate::win::ctx::SetsLastError for Usp10 {}
