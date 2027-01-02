//! gdiplus (GDI+) の関数と、その状態。

#[cfg(flux)]
extern crate flux_core;

mod attributes;
mod block;
mod brush;
mod cap;
mod effect;
pub use sake_gdiplus_core::cases;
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
mod reading;
mod text;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

use sake::win::leaf::{Reads, enter};
use sake_shlwapi::Shlwapi;

/// GDI+ の単精度の計算の丸めの向き。x64 の GDI+ は負の無限大の方向へ丸める。
pub(crate) const fn arithmetic(ctx: &sake::win::ctx::Ctx<'_, '_, Gdiplus>) -> sake_gdiplus_rules::arithmetic::Arithmetic {
    use sake_gdiplus_rules::arithmetic::Arithmetic;
    if ctx.view().is_wide() { Arithmetic::Lowered } else { Arithmetic::Nearest }
}

/// gdiplus の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Gdiplus {
    /// 起動の数から終了の数を引いた数。0 なら GDI+ は起きていない。
    pub(crate) running: u32,
    /// GdiplusStartup が渡して、まだ GdiplusShutdown に渡されていない印。
    pub(crate) tokens: BTreeSet<u32>,
    /// これまでに渡した印の数。
    pub(crate) made: u32,
    /// GdipAlloc が渡して、まだ GdipFree に渡されていないブロック。
    blocks: BTreeSet<u32>,
    /// 絵の画素と、色の並びを替えた貸し出しのために確保したブロック。
    pixels: BTreeSet<u32>,
    /// 絵の画素の持ち方。写しは同じ一つを分け合う。
    sheets: image::sheet::Sheets,
    /// 読み終えるのを待つファイル (要求の番号ごと)。
    pub(crate) reads: BTreeMap<kome::IoId, reading::Reading>,
    /// 書き終えるのを待つ絵のファイル (要求の番号ごと)。
    pub(crate) writes: BTreeMap<kome::IoId, image::save::Writing>,
    /// BMP の符号化器を使ったか。
    encoder_used: bool,
    /// ゲストに渡した物。
    objects: objects::Objects,
    /// 文字の滑らかさの既定 (`TextRenderingHint` の 0) の意味。まだ文章を置いていなければ `None`。
    system_hint: Option<sake_gdiplus_core::text::Hint>,
}

/// 書体の集まりに加えるファイルと、絵のファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, read| {
        let mut ctx: sake::win::ctx::Ctx<'_, '_, Gdiplus> = enter(loans, process, at)?;
        if ctx.dll().writes.contains_key(&read.io) {
            return image::save::settled(&mut ctx, read);
        }
        reading::settled(&mut ctx, read)
    },
    resumed: Some(|loans, process, at, io| {
        let (reading, writing) = {
            let mut ctx: sake::win::ctx::Ctx<'_, '_, Gdiplus> = enter(loans, (&mut *process.0, &mut *process.1), at)?;
            (ctx.dll_mut().reads.remove(&io), ctx.dll_mut().writes.remove(&io))
        };
        if let Some(writing) = writing {
            let (resume, blocks) = writing.arrived();
            return sake::win::step::arrived(resume, loans, process, at, &blocks).map(Some);
        }
        let Some(reading) = reading else { return Ok(None) };
        let (resume, blocks) = reading.arrived()?;
        sake::win::step::arrived(resume, loans, process, at, &blocks).map(Some)
    }),
    forget: |loans, win, io| {
        if let Some((gdiplus, _, _)) = <Gdiplus as sake::win::ctx::DllState>::lend(loans, win.process()) {
            gdiplus.reads.remove(&io);
            gdiplus.writes.remove(&io);
        }
        Ok(())
    },
};

sake::win::leaf::leaf!(Gdiplus, Gdiplus, over Desk, beside Shlwapi, reads READS);

/// この DLL の関数の表。win/gdiplus/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &attributes::APIS,
    &block::APIS,
    &brush::APIS,
    &clip::APIS,
    &image::codecs::APIS,
    &image::file::APIS,
    &image::load::APIS,
    &brush::line::APIS,
    &brush::path_gradient::APIS,
    &brush::texture::APIS,
    &cap::APIS,
    &effect::APIS,
    &font::APIS,
    &font::add::APIS,
    &font::collection::APIS,
    &format::APIS,
    &graphics::APIS,
    &image::APIS,
    &image::lock::APIS,
    &image::pixel::APIS,
    &image::resource::APIS,
    &image::save::APIS,
    &image::section::APIS,
    &matrix::APIS,
    &paint::APIS,
    &path::APIS,
    &pen::APIS,
    &region::APIS,
    &startup::APIS,
    &text::APIS,
];

impl sake::win::ctx::SetsLastError for Gdiplus {}
