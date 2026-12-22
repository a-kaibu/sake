//! 画素の形式の関数 (ChoosePixelFormat など)。規則は opengl32 の [`crate::win::opengl32::formats`]。gdi32 だけが持つのは、
//! opengl32 が載っていないときに呼び出しの間だけ読み込むこと ([`needs::with_pixel_formats`]) と、GetPixelFormat の最後の
//! エラー。全て Windows 実機 (guest/pixfmt.golden・guest/pixopen.golden) で測った。

use sake_gl::format::{DESCRIPTOR_LEN, Wanted};

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Opengl32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::opengl32::INVALID_PIXEL_FORMAT;
use crate::win::opengl32::formats::{Aim, Answer};

use super::{DcState, Gdi, Hgdi, Surface, needs};

/// 画素の形式の関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "ChoosePixelFormat", choose_pixel_format),
    api!(Gdi32, "DescribePixelFormat", describe_pixel_format),
    api!(Gdi32, "GetPixelFormat", get_pixel_format),
    api!(Gdi32, "SetPixelFormat", set_pixel_format),
    api!(Gdi32, "SwapBuffers", swap_buffers),
];

impl DcState {
    /// 描く先。
    ///
    /// # 契約
    /// - 後: DC を作ったときの描く先で、メモリ DC なら今選んでいるビットマップ @test(sake::guests pixopen::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) const fn surface(&self) -> Surface {
        self.surface
    }
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: 求めに最も近い形式の番号。DC でなければ 0 と ERROR_INVALID_HANDLE @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, Va)) -> Result<Reply, End>)]
fn choose_pixel_format(ctx: &mut Ctx<'_, '_, Gdi>, (dc, wanted): (u32, Va)) -> Result<Reply, End> {
    if needs::with_pixel_formats(ctx, Hgdi(dc), |_, aim| aim) == Aim::NotDc {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let bytes = match ctx.read_or_raise::<[u8; DESCRIPTOR_LEN]>(wanted)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    needs::with_pixel_formats(ctx, Hgdi(dc), |formats, aim| formats.choose("ChoosePixelFormat", aim, Wanted::read(&bytes)))?.reply(ctx)
}

/// # 契約
/// - 拒む: 書けない入れ物は access violation
/// - 後: 形式の数で、入れ物に形式の 40 バイトを書く。DC と番号と大きさの外れは 0 とその最後のエラー @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, Va)) -> Result<Reply, End>)]
fn describe_pixel_format(ctx: &mut Ctx<'_, '_, Gdi>, (dc, index, size, out): (u32, u32, u32, Va)) -> Result<Reply, End> {
    let (answer, bytes) = needs::with_pixel_formats(ctx, Hgdi(dc), |formats, aim| formats.describe(aim, index, size, out.get() != 0));
    if let Some(bytes) = bytes
        && let Err(reply) = ctx.write_or_raise(out, &bytes)?
    {
        return Ok(reply);
    }
    answer.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 選んだ形式。選んでいないか DC でなければ 0 で、プロセスで SetPixelFormat を一度でも呼んだ後だけ最後のエラーが ERROR_INVALID_PIXEL_FORMAT @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_pixel_format(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    let chosen = needs::with_pixel_formats(ctx, Hgdi(dc), |formats, aim| match aim {
        Aim::Live { target, .. } => formats.chosen(target),
        Aim::Ended | Aim::NotDc => None,
    });
    match chosen {
        Some(number) => Answer::quiet(number.get()),
        None if needs::pixel_format_asked(ctx) => Answer::fail(INVALID_PIXEL_FORMAT),
        None => Answer::quiet(0),
    }
    .reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: 選べたら 1。選べなければ 0 とその理由の最後のエラー @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_pixel_format(ctx: &mut Ctx<'_, '_, Gdi>, (dc, index, _wanted): (u32, u32, u32)) -> Result<Reply, End> {
    needs::ask_pixel_format(ctx);
    needs::with_pixel_formats(ctx, Hgdi(dc), |formats, aim| formats.set("SetPixelFormat", aim, index))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: 入れ替えたら (メモリ DC はいつも) 1。裏の面の無いウィンドウは 0、形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn swap_buffers(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    needs::with_pixel_formats(ctx, Hgdi(dc), |formats, aim| formats.seen(aim).swap()).ok_or(unsupported("SwapBuffers", Opengl32Case::EndedDc))?.reply(ctx)
}
