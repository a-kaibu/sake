//! msvfw32 の DrawDib の表と、gdi32 への頼み。処理は [`sake_media_core::drawdib`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{Coord, Extent, Hdc, Number, RasterOp};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_media_core::drawdib::{Dibs, DrawDibDraw, Paint, draw_dib_close, draw_dib_open};
use sake_save::Save;

use super::Msvfw32;

/// DrawDib の関数。
pub static APIS: [Api; 3] = [
    api!(Msvfw32, "DrawDibOpen", pure(dibs) draw_dib_open, loads Unmeasured),
    api!(Msvfw32, "DrawDibDraw", step(dibs) DrawDibDraw),
    api!(Msvfw32, "DrawDibClose", pure(dibs) draw_dib_close),
];

/// SRCCOPY・DIB_RGB_COLORS・COLORONCOLOR。
const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;
const COLORONCOLOR: u32 = 3;

/// DrawDib の関数の借りる状態。
fn dibs<'a>(ctx: &'a mut Ctx<'_, '_, Msvfw32>) -> Dibs<'a> {
    let process = ctx.process();
    let (msvfw32, _, env) = ctx.parts();
    Dibs { guest: Guest::new(env, process), open: &mut msvfw32.open, made: &mut msvfw32.made }
}

impl Carry<Msvfw32> for Paint {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Msvfw32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let dc = Hdc(self.dc);
        if self.set_mode {
            super::needs::set_stretch_mode(ctx, dc, Number(COLORONCOLOR))?;
        }
        let Some(blit) = self.copy else { return Ok(Carried::Now((), keep)) };
        let args = (dc, Coord(blit.to.x), Coord(blit.to.y), Extent(blit.size.width), Extent(blit.size.height), Coord(blit.from.x), Coord(blit.from.y), Extent(blit.source.width), Extent(blit.source.height), Va::new(blit.bits), Va::new(blit.header), Number(DIB_RGB_COLORS), RasterOp(SRCCOPY));
        let reply = super::needs::stretch(ctx, args)?;
        Ok(if matches!(reply, Reply::Return(_)) { Carried::Now((), keep) } else { Carried::Later(reply) })
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("DrawDibDraw の写しはその場で済む"))
    }
}
