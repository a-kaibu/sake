//! gdiplus (GDI+) の関数と、その状態。

mod block;
mod brush;
mod cap;
pub mod cases;
mod font;
mod format;
mod graphics;
mod image;
mod matrix;
mod needs;
mod objects;
mod paint;
mod path;
mod pen;
mod region;
pub(super) mod startup;
mod status;
mod text;

use std::collections::{BTreeMap, BTreeSet};

use self::font::add::settled;

/// gdiplus の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Gdiplus {
    /// 起動の数から終了の数を引いた数。0 なら GDI+ は起きていない。
    pub(in crate::win) running: u32,
    /// GdiplusStartup が渡して、まだ GdiplusShutdown に渡されていない印。
    pub(in crate::win) tokens: BTreeSet<u32>,
    /// これまでに渡した印の数。
    pub(in crate::win) made: u32,
    /// GdipAlloc が渡して、まだ GdipFree に渡されていないブロック。
    blocks: BTreeSet<u32>,
    /// 絵の画素と、色の並びを替えた貸し出しのために確保したブロック。
    pixels: BTreeSet<u32>,
    /// 絵の画素の持ち方。写しは同じ一つを分け合う。
    sheets: image::sheet::Sheets,
    /// 集まりに加えるファイルの読み込み (要求の番号ごとの、集まりのポインタ)。
    pub(in crate::win) font_reads: BTreeMap<kome::IoId, u32>,
    /// ゲストに渡した物。
    objects: objects::Objects,
    /// 文字の滑らかさの既定 (`TextRenderingHint` の 0) の意味。まだ文章を置いていなければ `None`。
    system_hint: Option<text::Hint>,
}

impl crate::win::ctx::DllState for Gdiplus {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.gdiplus, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.gdiplus
    }
}

/// gdiplus の葉の DLL。
#[derive(Debug)]
pub(in crate::win) struct GdiplusLeaf;

impl crate::win::leaf::Leaf for GdiplusLeaf {
    fn dll(&self) -> crate::win::api::Dll {
        crate::win::api::Dll::Gdiplus
    }

    fn tables(&self) -> &'static [&'static [crate::win::api::Api]] {
        &TABLES
    }

    fn settled(&self, win: &mut crate::win::Windows, env: &mut crate::win::Env<'_>, at: crate::win::api::At, read: crate::win::leaf::Finished<'_>) -> Result<crate::win::Answered, crate::end::End> {
        settled(&mut crate::win::ctx::Ctx::new(win, env, at), read.io, read.file, read.outcome, read.data)
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Gdiplus`] の [`crate::win::api::Dll::tables`])。win/gdiplus/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
static TABLES: [&[crate::win::api::Api]; 23] = [
    &block::APIS,
    &brush::APIS,
    &brush::line::APIS,
    &brush::path_gradient::APIS,
    &brush::texture::APIS,
    &cap::APIS,
    &font::APIS,
    &font::add::APIS,
    &font::collection::APIS,
    &format::APIS,
    &graphics::APIS,
    &image::APIS,
    &image::lock::APIS,
    &image::pixel::APIS,
    &image::section::APIS,
    &matrix::APIS,
    &paint::APIS,
    &path::APIS,
    &pen::APIS,
    &region::APIS,
    &startup::APIS,
    &text::APIS,
    &text::draw::APIS,
];

impl crate::win::ctx::SetsLastError for Gdiplus {}
