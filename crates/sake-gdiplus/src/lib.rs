//! gdiplus (GDI+) の関数と、その状態。

#[cfg(flux)]
extern crate flux_core;

mod attributes;
mod block;
mod brush;
mod cap;
pub mod cases;
mod font;
mod format;
mod clip;
mod graphics;
mod image;
mod matrix;
mod needs;
mod objects;
mod paint;
mod path;
mod pen;
mod region;
mod startup;
mod status;
mod text;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

use sake::win::leaf::{Reads, enter};

/// gdiplus の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Gdiplus {
    /// 起動の数から終了の数を引いた数。0 なら GDI+ は起きていない。
    #[save(1)]
    pub(crate) running: u32,
    /// GdiplusStartup が渡して、まだ GdiplusShutdown に渡されていない印。
    #[save(2)]
    pub(crate) tokens: BTreeSet<u32>,
    /// これまでに渡した印の数。
    #[save(3)]
    pub(crate) made: u32,
    /// GdipAlloc が渡して、まだ GdipFree に渡されていないブロック。
    #[save(4)]
    blocks: BTreeSet<u32>,
    /// 絵の画素と、色の並びを替えた貸し出しのために確保したブロック。
    #[save(5)]
    pixels: BTreeSet<u32>,
    /// 絵の画素の持ち方。写しは同じ一つを分け合う。
    #[save(6)]
    sheets: image::sheet::Sheets,
    /// 集まりに加えるファイルの読み込み (要求の番号ごとの、集まりのポインタ)。
    #[save(7)]
    pub(crate) font_reads: BTreeMap<kome::IoId, u32>,
    /// 絵を読むファイルの読み込み (要求の番号ごとの、呼ばれた関数と出力先)。
    #[save(10, absent = BTreeMap::new())]
    pub(crate) image_reads: BTreeMap<kome::IoId, image::file::Asked>,
    /// ゲストに渡した物。
    #[save(8)]
    objects: objects::Objects,
    /// 文字の滑らかさの既定 (`TextRenderingHint` の 0) の意味。まだ文章を置いていなければ `None`。
    #[save(9)]
    system_hint: Option<text::Hint>,
}

/// 書体の集まりに加えるファイルと、絵のファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, read| {
        let mut ctx: sake::win::ctx::Ctx<'_, '_, Gdiplus> = enter(loans, process, at)?;
        match ctx.dll_mut().image_reads.remove(&read.io) {
            Some(asked) => image::file::settled(&mut ctx, asked, read),
            None => font::add::settled(&mut ctx, read),
        }
    },
    resumed: None,
    forget: |loans, win, io| {
        if let Some((gdiplus, _, _)) = <Gdiplus as sake::win::ctx::DllState>::lend(loans, win.process()) {
            gdiplus.font_reads.remove(&io);
            gdiplus.image_reads.remove(&io);
        }
        Ok(())
    },
};

sake::win::leaf::leaf!(Gdiplus, Gdiplus, over Desk, reads READS);

/// この DLL の関数の表。win/gdiplus/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &attributes::APIS,
    &block::APIS,
    &brush::APIS,
    &clip::APIS,
    &image::codecs::APIS,
    &image::file::APIS,
    &image::load::APIS,
    &text::ranges::APIS,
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
    &paint::picture::APIS,
    &path::APIS,
    &pen::APIS,
    &region::APIS,
    &startup::APIS,
    &text::APIS,
    &text::draw::APIS,
];

impl sake::win::ctx::SetsLastError for Gdiplus {}
