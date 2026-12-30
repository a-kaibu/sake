//! `GdipLoadImageFromStream(ICM)` と `GdipCreateBitmapFromStream(ICM)` の表の行と、流れとヒープの頼みの運び方。処理は
//! [`sake_gdiplus_core::image::stream`]。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdiplus_core::image::stream::{Got, LoadFromStream, Wanted};
use sake_save::Save;
use std::fmt::Debug;

use crate::Gdiplus;
use crate::image::view;
use crate::needs;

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
