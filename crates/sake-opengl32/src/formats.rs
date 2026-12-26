//! 描く先ごとの画素の形式。gdi32 の ChoosePixelFormat などと opengl32 の wglChoosePixelFormat などが、同じ規則で答える。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use sake_gl::memory::Places;
use sake_gl::format::{DESCRIPTOR_LEN, Number, Wanted};
use sake_gl::surface::{self, MAIN_PLANE, Refused};

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, Index};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake::win::{Reply, state};

use super::answers::{Aim, Answer, Respond, Seen, Target, halted, win_error};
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

impl Opengl32 {
    /// 描く先 `target` に選んだ形式。
    ///
    /// # 契約
    /// - 拒む: 選んでいなければ `None`
    /// - 後: [`Opengl32::set`] で選んだ形式 @test(sake::guests pixopen::the_default_host_matches_windows)
    pub(crate) fn chosen(&self, target: Target) -> Option<Number> {
        self.formats.get(&target).copied()
    }

    /// 描く先の形式を選ぶ (SetPixelFormat)。一つの描く先には一度だけ選べる。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `End`
    /// - 後: 選べたら 1 で、[`Opengl32::chosen`] がその形式。同じ形式をもう一度選んでも 1。DC でなければ ERROR_INVALID_HANDLE、番号の外は ERROR_INVALID_PARAMETER、違う形式を選んだ後は ERROR_INVALID_PIXEL_FORMAT、ウィンドウに描けない形式は ERROR_INVALID_FLAGS、色のビット数の違うビットマップは ERROR_INVALID_FUNCTION で 0。ビットマップに描けない形式は最後のエラーを変えずに 0 @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests pixfmt::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも (範囲の外は 0 で答える)
    #[flux_rs::spec(fn(&mut Self, &str, Aim, u32) -> Result<Answer, End>)]
    pub(crate) fn set(&mut self, api: &'static str, aim: Aim, index: u32) -> Result<Answer, End> {
        let (answer, settled) = self.seen(aim).settle(index, surface::listing_error(self.listed)).map_err(halted(api))?;
        self.listed |= matches!(aim, Aim::Live { .. });
        if let Some((target, number)) = settled {
            self.formats.insert(target, number);
        }
        Ok(answer)
    }

    /// 描く先 `aim` の、選んだ形式と面の有り無し。
    ///
    /// # 契約
    /// - 後: 生きている描く先なら、最後に選んだ形式と、文脈を今のものにしたことがあるか @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(crate) fn seen(&self, aim: Aim) -> Seen {
        match aim {
            Aim::Live { target, depth, .. } => Seen::Live { target, depth, chosen: self.chosen(target), linked: self.surfaces.contains_key(&target) },
            Aim::Ended => Seen::Ended,
            Aim::NotDc => Seen::NotDc,
        }
    }
}

/// wglSwapMultipleBuffers が一度に受け付ける数 (WGL_SWAPMULTIPLE_MAX)。
const MOST_SWAPS: u32 = 16;

/// ゲストの求め `wanted` を読んで、最も近い形式を選ぶ (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: [`surface::choose`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    surface::choose(&mut ctx.dll_mut().listed, &aim, Wanted::read(&bytes)).map_err(halted(api))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: [`surface::choose`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Va)) -> Result<Reply, End>)]
fn wgl_choose_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Va)) -> Result<Reply, End> {
    choose_format(ctx, "wglChoosePixelFormat", args)
}

/// # 契約
/// - 拒む: [`describe_pixel_format`] の拒むもの
/// - 後: [`describe_pixel_format`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, DataLength, Va)) -> Result<Reply, End>)]
fn wgl_describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Index, DataLength, Va)) -> Result<Reply, End> {
    describe_pixel_format(ctx, "wglDescribePixelFormat", args)
}

/// # 契約
/// - 拒む: 書けない入れ物は access violation
/// - 後: [`surface::describe`] の答えで、書くバイトがあれば入れ物に書く @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &str, (Hgdi, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, api: &'static str, (dc, index, size, out): (Hgdi, Index, DataLength, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, api, dc)?;
    let (answer, bytes) = surface::describe(&mut ctx.dll_mut().listed, &aim, surface::Described { index: index.0, size: size.0 }, out.get() != 0);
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn wgl_get_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    match needs::aim(ctx, "wglGetPixelFormat", dc)? {
        Aim::Live { target, .. } if let Some(number) = ctx.dll().chosen(target) => Ok(Reply::Return(number.get())),
        Aim::Live { .. } | Aim::Ended | Aim::NotDc => ctx.fail(win_error(Refused::InvalidPixelFormat), 0),
    }
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Opengl32::set`] の答え @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, Va)) -> Result<Reply, End>)]
fn wgl_set_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, _wanted): (Hgdi, Index, Va)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, "wglSetPixelFormat", dc)?;
    ctx.dll_mut().set("wglSetPixelFormat", aim, index.0)?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Seen::swap`] の答え。裏の面があればウィンドウに写す @test(sake::guests glshare::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn wgl_swap_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    flip(ctx, "wglSwapBuffers", (dc, MAIN_PLANE), |seen, _| seen.swap())?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない並びは access violation
/// - 後: 並びの DC とビットの組ごとに [`Seen::swap_one`] を行い、値を下から順のビットにして返す。16 を超える数は 0 と ERROR_INVALID_FUNCTION @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
