//! gdiplus (GDI+) の関数と、その状態。

pub mod cases;
pub(super) mod matrix;
mod needs;
mod real;
pub(super) mod startup;
mod status;

use std::collections::{BTreeMap, BTreeSet};

/// gdiplus の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Gdiplus {
    /// 起動の数から終了の数を引いた数。0 なら GDI+ は起きていない。
    pub(in crate::win) running: u32,
    /// GdiplusStartup が渡して、まだ GdiplusShutdown に渡されていない印。
    pub(in crate::win) tokens: BTreeSet<u32>,
    /// これまでに渡した印の数。
    pub(in crate::win) made: u32,
    /// ゲストに渡したポインタから、その行列へ。
    matrices: BTreeMap<u32, matrix::Matrix>,
    /// これまでに渡した行列の数。
    matrices_made: u32,
}

impl Gdiplus {
    /// 渡した物を全て消す (GDI+ が終わると、残ったポインタは使えない)。
    ///
    /// # 契約
    /// - 後: 行列の表は空で、これまでに渡した数はそのまま
    /// - 変える: self
    fn drop_objects(&mut self) {
        self.matrices.clear();
    }
}

impl crate::win::ctx::DllState for Gdiplus {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.gdiplus, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.gdiplus
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Gdiplus`] の [`crate::win::api::Dll::tables`])。win/gdiplus/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &matrix::APIS,
    &startup::APIS,
];

impl crate::win::ctx::SetsLastError for Gdiplus {}
