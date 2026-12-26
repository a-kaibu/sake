//! gdi32 の画素の形式の関数 (ChoosePixelFormat など) の中身。gdi32 が、opengl32 を載せてから呼ぶ ([`ENTRIES`])。規則は [`super::formats`] と
//! 同じで、違うのは GetPixelFormat の最後のエラー。全て Windows 実機 (guest/pixfmt.golden・guest/pixopen.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{DataLength, Index};
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;

use sake_gl::surface::{MAIN_PLANE, Refused};

use super::answers::{Aim, Answer, Respond};
use super::formats;
use super::paint::flip;
use super::{Opengl32, needs};

/// gdi32 が呼ぶ入口。
pub static ENTRIES: [Api; 5] = [
    api!(Opengl32, "ChoosePixelFormat", choose_pixel_format),
    api!(Opengl32, "DescribePixelFormat", describe_pixel_format),
    api!(Opengl32, "GetPixelFormat", get_pixel_format),
    api!(Opengl32, "SetPixelFormat", set_pixel_format),
    api!(Opengl32, "SwapBuffers", swap_buffers),
];

/// opengl32 が載っていなければ、Windows の gdi32 は呼び出しの間だけ読み込んで放すので、`call` の後に読み込んでいる間だけ続く状態を捨てる
/// (guest/pixfmt.golden)。
///
/// # 契約
/// - 拒む: `call` の拒むもの
/// - 後: `call` の答え。opengl32 が載っていれば `call` の変えた状態が残る @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `call` の途中で止まる
fn while_loaded(ctx: &mut Ctx<'_, '_, Opengl32>, call: impl FnOnce(&mut Ctx<'_, '_, Opengl32>) -> Result<Reply, End>) -> Result<Reply, End> {
    let reply = call(ctx)?;
    if !ctx.view().table_loaded("opengl32") {
        ctx.dll_mut().unload();
    }
    Ok(reply)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。読めない求めは access violation
/// - 後: 求めに最も近い形式の番号。DC でなければ 0 と ERROR_INVALID_HANDLE @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Va)) -> Result<Reply, End>)]
fn choose_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Va)) -> Result<Reply, End> {
    while_loaded(ctx, |ctx| formats::choose_format(ctx, "ChoosePixelFormat", args))
}

/// # 契約
/// - 拒む: 書けない入れ物は access violation
/// - 後: 形式の数で、入れ物に形式の 40 バイトを書く。DC と番号と大きさの外れは 0 とその最後のエラー @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, DataLength, Va)) -> Result<Reply, End>)]
fn describe_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, args: (Hgdi, Index, DataLength, Va)) -> Result<Reply, End> {
    while_loaded(ctx, |ctx| formats::describe_pixel_format(ctx, "DescribePixelFormat", args))
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 選んだ形式。選んでいないか DC でなければ 0 で、プロセスで SetPixelFormat を一度でも呼んだ後だけ最後のエラーが ERROR_INVALID_PIXEL_FORMAT @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn get_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    while_loaded(ctx, |ctx| {
        let chosen = match needs::aim(ctx, "GetPixelFormat", dc)? {
            Aim::Live { target, .. } => ctx.dll().chosen(target),
            Aim::Ended | Aim::NotDc => None,
        };
        match chosen {
            Some(number) => Answer::quiet(number.get()),
            None if ctx.dll().asked => Answer::fail(Refused::InvalidPixelFormat),
            None => Answer::quiet(0),
        }
        .reply(ctx)
    })
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: 選べたら 1。選べなければ 0 とその理由の最後のエラー @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Index, Va)) -> Result<Reply, End>)]
fn set_pixel_format(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, _wanted): (Hgdi, Index, Va)) -> Result<Reply, End> {
    while_loaded(ctx, |ctx| {
        let aim = needs::aim(ctx, "SetPixelFormat", dc)?;
        let state = ctx.dll_mut();
        state.asked = true;
        state.set("SetPixelFormat", aim, index.0)?.reply(ctx)
    })
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: 入れ替えたら (メモリ DC はいつも) 1。裏の面の無いウィンドウは 0、形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE @test(sake::guests pixfmt::the_default_host_matches_windows) @test(sake::guests pixopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn swap_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    while_loaded(ctx, |ctx| {
        flip(ctx, "SwapBuffers", (dc, MAIN_PLANE), |seen, _| seen.swap())?.reply(ctx)
    })
}
