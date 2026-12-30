//! 描く先ごとの画素の形式。gdi32 の ChoosePixelFormat などと opengl32 の wglChoosePixelFormat などが、同じ規則で答える。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use sake_gl::memory::Places;
use sake_gl::format::{DESCRIPTOR_LEN, Wanted};
use sake_gl::surface::{self, MAIN_PLANE, Refused};

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, Index};
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake::win::{Reply, state};

use super::answers::{Aim, Answer, Respond, Seen, halted};
use sake_gl::driver::calls::win_error;
use super::paint::flip;
use super::{Opengl32, needs};

/// 画素の形式の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglChoosePixelFormat", wgl_choose_pixel_format),
    api!(Opengl32, "wglDescribePixelFormat", wgl_describe_pixel_format),
    api!(Opengl32, "wglGetPixelFormat", wgl_get_pixel_format),
    api!(Opengl32, "wglSetPixelFormat", wgl_set_pixel_format),
    api!(Opengl32, "wglSwapBuffers", wgl_swap_buffers),
    api!(Opengl32, "wglSwapMultipleBuffers", wgl_swap_multiple_buffers),
];

/// wglSwapMultipleBuffers が一度に受け付ける数 (WGL_SWAPMULTIPLE_MAX)。
const MOST_SWAPS: u32 = 16;

/// ゲストの求め `wanted` を読んで、最も近い形式を選ぶ (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: [`surface::choose`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Va)) -> Result<Reply, End>)]
pub(super) fn choose_format(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, wanted): (Hgdi, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, api, dc)?;
    if aim == Aim::NotDc {
        return Answer::fail(Refused::InvalidHandle).reply(ctx);
    }
    let bytes = match ctx.read_or_raise::<[u8; DESCRIPTOR_LEN]>(wanted)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    surface::choose(&mut ctx.dll_mut().driver.listed, &aim, Wanted::read(&bytes)).map_err(halted(api))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: [`surface::choose`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Va)) -> Result<Reply, End>)]
fn wgl_choose_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Va)) -> Result<Reply, End> {
    choose_format(ctx, "wglChoosePixelFormat", args)
}

/// # 契約
/// - 拒む: [`describe_pixel_format`] の拒むもの
/// - 後: [`describe_pixel_format`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, DataLength, Va)) -> Result<Reply, End>)]
fn wgl_describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Index, DataLength, Va)) -> Result<Reply, End> {
    describe_pixel_format(ctx, "wglDescribePixelFormat", args)
}

/// # 契約
/// - 拒む: 書けない入れ物は access violation
/// - 後: [`surface::describe`] の答えで、書くバイトがあれば入れ物に書く @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, index, size, out): (Hgdi, Index, DataLength, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, api, dc)?;
    let (answer, bytes) = surface::describe(&mut ctx.dll_mut().driver.listed, &aim, surface::Described { index: index.0, size: size.0 }, out.get() != 0);
    if let Some(bytes) = bytes
        && let Err(reply) = ctx.write_or_raise(out, &bytes)?
    {
        return Ok(reply);
    }
    answer.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 選んだ形式。選んでいないか DC でなければ 0 と ERROR_INVALID_PIXEL_FORMAT @test(sake::guests wglctx::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn wgl_get_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    match needs::aim(ctx, "wglGetPixelFormat", dc)? {
        Aim::Live { target, .. } if let Some(number) = ctx.dll().driver.chosen(target) => Ok(Reply::Return(number.get())),
        Aim::Live { .. } | Aim::Ended | Aim::NotDc => ctx.fail(win_error(Refused::InvalidPixelFormat), 0),
    }
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Opengl32::set`] の答え @test(sake::guests pixopen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, Va)) -> Result<Reply, End>)]
fn wgl_set_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, _wanted): (Hgdi, Index, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, "wglSetPixelFormat", dc)?;
    ctx.dll_mut().driver.set(aim, index.0).map_err(|halt| ended("wglSetPixelFormat", halt))?.reply(ctx)
}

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
