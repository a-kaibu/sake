//! wglGetProcAddress・wglGetDefaultProcAddress と、それらが番地を返す拡張の関数。名前は [`Extension`]、測ったことは guest/wglproc.golden と
//! guest/wglext.golden。

use core::fmt::Debug;

use sake::end::End;
use sake::run::OpenGl;
use sake::win::api::{Api, Dll, api};
use sake::win::args::{Coord, GlBits, GlEnum};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gl::driver::address::{ExtensionAddress, GetProcAddress, ProcAddress, TextAddress};
use sake_gl::extension::Extension;
use sake_gl::frame::blit::{Blit, Corners};
use sake_gl::order::Order;
use sake_save::Save;

use super::contexts::wgl;
use super::entries::{ENTRIES, MODERN};
use super::{Opengl32, needs};

/// 名前を引く関数。
pub static APIS: [Api; 2] = [api!(Opengl32, "wglGetDefaultProcAddress", narrow step(wgl) GetProcAddress<false>), api!(Opengl32, "wglGetProcAddress", narrow step(wgl) GetProcAddress<true>)];

/// 2.x の関数のうち、名前が `name` のもの。
///
/// # 契約
/// - 後: 2.x の関数の名前か `None` @test(sake::guests gl2buffer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8]) -> Option<&str>)]
fn modern(name: &[u8]) -> Option<&'static str> {
    ENTRIES.iter().skip(MODERN).find(|api| api.name.as_bytes() == name).map(|api| api.name)
}

impl Carry<Opengl32> for ProcAddress {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        let driver = ctx.core().opengl == OpenGl::Driver;
        let address = match Extension::named(&self.0).map(Extension::name).or_else(|| modern(&self.0).filter(|_| driver)) {
            Some(name) => Some(ctx.entry_address(Dll::Opengl32, name)?),
            None => None,
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("番地を尋ねる頼みは、その場で済む"))
    }
}

impl Carry<Opengl32> for TextAddress {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(needs::text_address(ctx, self.0)?, keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("文字列の番地を尋ねる頼みは、その場で済む"))
    }
}

impl Carry<Opengl32> for ExtensionAddress {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Opengl32>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Now(needs::extension_address(ctx, self.0)?, keep))
    }

    fn received(_arrived: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("拡張の名前の番地を尋ねる頼みは、その場で済む"))
    }
}

/// `glBlitFramebuffer(srcX0, srcY0, srcX1, srcY1, dstX0, dstY0, dstX1, dstY1, mask, filter)` の引数。
pub(super) type BlitArgs = (Coord, Coord, Coord, Coord, Coord, Coord, Coord, Coord, GlBits, GlEnum);

/// 引数から呼び出しを作る。
pub(super) const fn blit_order((Coord(left), Coord(bottom), Coord(right), Coord(top), Coord(x0), Coord(y0), Coord(x1), Coord(y1), GlBits(mask), GlEnum(filter)): BlitArgs) -> Order {
    Order::Blit(Blit { from: Corners { left, bottom, right, top }, to: Corners { left: x0, bottom: y0, right: x1, top: y1 }, mask, filter })
}
