//! 画素の形式の関数の表の行 (中身は [`sake_gl::driver::pixel`]) と、面の入れ替え。

use sake_gl::driver::calls::{Aimed, win_error};
use sake_gl::driver::pixel;
use sake_gl::memory::Places;
use sake_gl::surface::MAIN_PLANE;

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake::win::{Reply, state};

use super::answers::{Respond, Seen};
use super::contexts::wgl;
use super::paint::flip;
use super::Opengl32;

/// 画素の形式と入れ替えの関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglChoosePixelFormat", narrow step(wgl) Aimed<pixel::ChooseFormat>),
    api!(Opengl32, "wglDescribePixelFormat", narrow step(wgl) Aimed<pixel::DescribeFormat>),
    api!(Opengl32, "wglGetPixelFormat", narrow step(wgl) Aimed<pixel::GetFormat>),
    api!(Opengl32, "wglSetPixelFormat", narrow step(wgl) Aimed<pixel::SetFormat>),
    api!(Opengl32, "wglSwapBuffers", wgl_swap_buffers),
    api!(Opengl32, "wglSwapMultipleBuffers", wgl_swap_multiple_buffers),
];

/// wglSwapMultipleBuffers が一度に受け付ける数 (WGL_SWAPMULTIPLE_MAX)。
const MOST_SWAPS: u32 = 16;

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Seen::swap`] の答え。裏の面があればウィンドウに写す @test(sake::guests glshare::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn wgl_swap_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    flip(ctx, "wglSwapBuffers", (dc, MAIN_PLANE), |seen, _| seen.swap())?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない並びは access violation
/// - 後: 並びの DC とビットの組ごとに [`Seen::swap_one`] を行い、値を下から順のビットにして返す。16 を超える数は 0 と ERROR_INVALID_FUNCTION @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (DataLength, Va)) -> Result<Reply, End>)]
fn wgl_swap_multiple_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (count, swaps): (DataLength, Va)) -> Result<Reply, End> {
    if count.0 > MOST_SWAPS {
        return ctx.fail(WinError::INVALID_FUNCTION, 0);
    }
    let mut done = 0u32;
    let at = ctx.at();
    for index in 0..count.0 {
        let from = Places { start: swaps.get(), stride: 8 }.checked(index).map(Va::new).ok_or(state("入れ替えの並びの番地"))?;
        let [dc, planes] = match abi::read_value::<[u32; 2]>(ctx.process(), ctx.env(), from).or_raise(at)? {
            Ok(pair) => pair,
            Err(reply) => return Ok(reply),
        };
        let answer = flip(ctx, "wglSwapMultipleBuffers", (Hgdi(dc), planes), Seen::swap_one)?;
        if let Some(error) = answer.error {
            ctx.set_last_error(win_error(error))?;
        }
        done |= answer.value.unbounded_shl(index);
    }
    Ok(Reply::Return(done))
}
