//! `GdipLoadImageFromStream(ICM)` と `GdipCreateBitmapFromStream(ICM)` の表の行と、流れとヒープの頼みの運び方。処理は
//! [`sake_gdiplus_core::image::stream`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdiplus_core::image::stream::{Got, LoadFromStream, Wanted, format_of};
use sake_gdiplus_rules::loaded::Loaded;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_save::Save;
use std::fmt::Debug;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::image::sheet::{self, Placed as _};
use crate::image::view;
use crate::needs;
use crate::status::{Answer, Status};

impl Carry<Gdiplus> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let api = keep.api();
        let got = match self {
            Wanted::Read(stream) => {
                let read = if needs::stream_position(ctx, api, stream)?.is_some() {
                    needs::seek_stream(ctx, api, stream, 0)?;
                    needs::rest_of_stream(ctx, api, stream)?
                } else {
                    None
                };
                Got::Read(read)
            }
            Wanted::Seek { stream, at } => {
                needs::seek_stream(ctx, api, stream, at)?;
                Got::Done
            }
            Wanted::Hold { stream, times } => {
                for _ in 0..times {
                    needs::count_stream(ctx, api, stream, true)?;
                }
                Got::Done
            }
            Wanted::Block(size) => Got::Block(ctx.heap_alloc_zeroed(size)?),
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Got, End> {
        Err(End::Broken(sake::end::Broken::State("その場で済む流れの頼みに、後からの知らせが届いた")))
    }
}

/// 流れから絵を読む関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipLoadImageFromStream", narrow step(view) LoadFromStream),
    api!(Gdiplus, "GdipLoadImageFromStreamICM", narrow step(view) LoadFromStream),
    api!(Gdiplus, "GdipCreateBitmapFromStream", narrow step(view) LoadFromStream),
    api!(Gdiplus, "GdipCreateBitmapFromStreamICM", narrow step(view) LoadFromStream),
];

/// 読んだ絵の画素を写した新しい画素の番号。
///
/// # 契約
/// - 拒む: 画素を確保できなければ OutOfMemory の答え、書けなければその答え、kome の失敗なら `End`
/// - 後: 持ち直した形式の画素とパレットを持つ番号。読んだ元はまだ無い @test(sake::guests gdipload::the_default_host_matches_windows) @test(sake::guests gdipfile::the_default_host_matches_windows)
pub(super) fn copied(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, loaded: &Loaded) -> Result<Result<u32, Reply>, End> {
    let format = format_of(loaded.shape);
    let Some(plane) = sheet::fresh_plane(ctx, format, loaded.size)? else { return Ok(Err(Status::OutOfMemory.reply())) };
    for (y, row) in (0..plane.height).zip(&loaded.rows) {
        let kept = row.get(..plane.span(plane.width)).ok_or_else(|| unsupported(api, GdiplusCase::UnmeasuredImage))?;
        if let Err(reply) = ctx.write_or_raise(plane.place(0, y).0, kept)? {
            return Ok(Err(reply));
        }
    }
    let palette = Palette { flags: loaded.palette.0, colors: loaded.palette.1.clone() };
    Ok(Ok(sheet::add_sheet(ctx, api, (plane, palette, true))?))
}
