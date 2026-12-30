//! 重ねの面の関数の表の行 (中身は [`sake_gl::driver::pixel`]) と、裏の面の入れ替え。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::GlBits;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gl::driver::calls::Aimed;
use sake_gl::driver::pixel;

use super::contexts::wgl;
use super::paint::flip;
use super::answers::{Respond, Seen};
use super::Opengl32;

/// 重ねの面の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglCreateLayerContext", narrow step(wgl) Aimed<pixel::CreateLayerContext>),
    api!(Opengl32, "wglDescribeLayerPlane", narrow step(wgl) Aimed<pixel::DescribeLayerPlane>),
    api!(Opengl32, "wglGetLayerPaletteEntries", narrow step(wgl) Aimed<pixel::LayerPaletteEntries>),
    api!(Opengl32, "wglRealizeLayerPalette", narrow step(wgl) Aimed<pixel::RealizeLayerPalette>),
    api!(Opengl32, "wglSetLayerPaletteEntries", narrow step(wgl) Aimed<pixel::LayerPaletteEntries>),
    api!(Opengl32, "wglSwapLayerBuffers", wgl_swap_layer_buffers),
];

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Seen::swap_layers`] の答え。主の面を求めれば裏の面をウィンドウに写す @test(sake::guests glshare::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, GlBits)) -> Result<Reply, End>)]
fn wgl_swap_layer_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, planes): (Hgdi, GlBits)) -> Result<Reply, End> {
    flip(ctx, "wglSwapLayerBuffers", (dc, planes.0), Seen::swap_layers)?.reply(ctx)
}
