//! 文字の並びの描画の頼みの運び方。読み取りは `sake_d2d1_core::glyphs`、置き場所と判定は [`sake_d2d1_core::text`]。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d2d1_core::glyphs::Glyphing;
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::invoke::{Floating, Invoke, Returned};

use super::D2d1;
use super::cases::D2d1Case;
use sake::win::api::unsupported;

mod draw;
mod raster;

/// 方法の名前。
pub(super) const API: &str = "ID2D1RenderTarget::DrawGlyphRun";

/// D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE (0 は既定)。
pub(super) const CLEARTYPE: u32 = 1;

/// D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE。
pub(super) const GRAYSCALE: u32 = 2;

/// D2D1_TEXT_ANTIALIAS_MODE_ALIASED。
pub(super) const ALIASED: u32 = 3;

/// DWRITE_FONT_SIMULATIONS の太字。
pub(super) const BOLD: u32 = 1;

/// DWRITE_FONT_SIMULATIONS の斜体。
pub(super) const OBLIQUE: u32 = 2;

/// DWRITE_MEASURING_MODE の NATURAL (丸めない設計の送り幅)。
pub(super) const MEASURED_NATURAL: u32 = 0;

/// DWRITE_MEASURING_MODE の GDI_NATURAL (一番大きい値)。
pub(super) const NATURAL_GDI: u32 = 2;

/// 測っていない描き方。
pub(super) fn unmeasured() -> End {
    unsupported(API, D2d1Case::UnmeasuredText)
}

impl Carry<D2d1> for Glyphing {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Glyphing::Call(invoke) => invoke.carry(ctx, keep),
            Glyphing::Single(invoke) => Floating(invoke).carry(ctx, keep),
            Glyphing::Draw { run, name, index } => {
                draw::draw(ctx, &run, &name, host_len(index))?;
                Ok(Carried::Now(Returned { value: 0, blocks: Vec::new() }, keep))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}
