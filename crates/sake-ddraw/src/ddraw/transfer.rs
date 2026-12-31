//! 転送の頼み [`BlitAsk`] の運び方と、まだ core に移していない描画が使う帯の読み書き。

mod band;
pub(super) use band::{read_band, read_surface_band, write_band};
pub(super) use sake_ddraw_core::transfer::band::Band;

use core::fmt::Debug;

use sake::end::End;
use sake::guest::host_len;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep, ended};
use sake_ddraw_core::transfer::window::Seen;
use sake_ddraw_core::transfer::{BlitAsk, BlitTold, Loading};
use sake_raster::surface::plane::Rect;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::Ddraw;
use super::needs::{draw_on_window, window_of};
use super::screen::present;
use super::surface::surfaces;

impl Carry<Ddraw> for BlitAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<BlitTold, N>, End> {
        let told = match self {
            Self::Look(hwnd) => BlitTold::Window(window_of(ctx, Hwnd(hwnd)).map(|window| Seen { client: window.client(), visible: window.visible() })),
            Self::Draw(drawing) => {
                draw_on_window(ctx, Hwnd(drawing.hwnd), |surface| {
                    surface.resize(host_len(drawing.face.bytes()), 0);
                    drawing.apply(surface).map_err(|halt| ended("IDirectDrawSurface7::Blt", halt))
                })?;
                BlitTold::Done
            }
            Self::Present(surface) => {
                present(ctx, surface)?;
                BlitTold::Done
            }
        };
        Ok(Carried::Now(told, keep))
    }

    fn received(_: Arrived<'_>) -> Result<BlitTold, End> {
        Err(state("その場で済む転送の手に、後からの知らせが届いた"))
    }
}

/// 同じ大きさの面の間の、クリップも拡大も無い転送 (IDirect3DDevice7::Load)。
pub(super) fn load(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, source: u32, from: Rect, to: Rect) -> Result<(), End> {
    sake_ddraw_core::transfer::load(surfaces(ctx), Loading { target: this, source, from, to }).map_err(|halt| ended(api, halt))?;
    present(ctx, this)
}
