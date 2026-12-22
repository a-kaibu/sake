//! 重ねの面の関数 (wglDescribeLayerPlane など)。「GDI Generic」の形式は重ねの面を一つも持たないので、主の面 (0 番) だけが
//! 番号として通る。全て Windows 実機 (guest/wglctx.golden) で測った。

use sake_gl::format::Number;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::formats::{Aim, Answer};
use super::{Opengl32, needs};

/// 重ねの面の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "wglCreateLayerContext", wgl_create_layer_context),
    api!(Opengl32, "wglDescribeLayerPlane", wgl_describe_layer_plane),
    api!(Opengl32, "wglGetLayerPaletteEntries", wgl_get_layer_palette_entries),
    api!(Opengl32, "wglRealizeLayerPalette", wgl_realize_layer_palette),
    api!(Opengl32, "wglSetLayerPaletteEntries", wgl_set_layer_palette_entries),
    api!(Opengl32, "wglSwapLayerBuffers", wgl_swap_layer_buffers),
];

/// # 契約
/// - 拒む: 消した DC なら `End`。ハンドルが尽きれば `Limit(Objects)`
/// - 後: 主の面 (0 番) なら wglCreateContext と同じ。DC でなければ ERROR_INVALID_HANDLE、形式を選んでいなければ ERROR_INVALID_PIXEL_FORMAT、重ねの面は ERROR_INVALID_PARAMETER、下敷きの面 (負の番号) は最後のエラーを変えずに 0 @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, i32)) -> Result<Reply, End>)]
fn wgl_create_layer_context(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, plane): (u32, i32)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    match aim {
        Aim::Live { target, .. } if ctx.dll().chosen(target).is_some() && plane != 0 => {
            if plane < 0 { Answer::quiet(0) } else { Answer::fail(WinError::INVALID_PARAMETER) }.reply(ctx)
        }
        Aim::Live { .. } | Aim::Ended | Aim::NotDc => ctx.dll_mut().create(aim)?.reply(ctx),
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: いつも 0。DC でなければ ERROR_INVALID_HANDLE、形式の番号の外と主の面でない番号は ERROR_INVALID_PARAMETER、主の面なら最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32, i32, u32, u32)) -> Result<Reply, End>)]
fn wgl_describe_layer_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, index, plane, _size, _out): (u32, u32, i32, u32, u32)) -> Result<Reply, End> {
    match needs::aim(ctx, dc) {
        Aim::NotDc => Answer::fail(WinError::INVALID_HANDLE),
        Aim::Live { .. } | Aim::Ended if Number::new(index).is_some() && plane == 0 => Answer::quiet(0),
        Aim::Live { .. } | Aim::Ended => Answer::fail(WinError::INVALID_PARAMETER),
    }
    .reply(ctx)
}

/// 重ねの面の色表の関数の答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: いつも 0。形式を選んだ DC の主の面でない番号だけが、最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, u32, i32) -> Result<Reply, End>)]
fn no_palette(ctx: &mut Ctx<'_, '_, Opengl32>, dc: u32, plane: i32) -> Result<Reply, End> {
    match needs::aim(ctx, dc) {
        Aim::Live { target, .. } if ctx.dll().chosen(target).is_some() && plane != 0 => Answer::fail(WinError::INVALID_PARAMETER),
        Aim::Live { .. } | Aim::Ended | Aim::NotDc => Answer::quiet(0),
    }
    .reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`no_palette`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, i32, u32, u32, u32)) -> Result<Reply, End>)]
fn wgl_get_layer_palette_entries(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, plane, _start, _count, _out): (u32, i32, u32, u32, u32)) -> Result<Reply, End> {
    no_palette(ctx, dc, plane)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`no_palette`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, i32, u32)) -> Result<Reply, End>)]
fn wgl_realize_layer_palette(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, plane, _realize): (u32, i32, u32)) -> Result<Reply, End> {
    no_palette(ctx, dc, plane)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`no_palette`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, i32, u32, u32, u32)) -> Result<Reply, End>)]
fn wgl_set_layer_palette_entries(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, plane, _start, _count, _colors): (u32, i32, u32, u32, u32)) -> Result<Reply, End> {
    no_palette(ctx, dc, plane)
}

/// # 契約
/// - 拒む: 消した DC なら `End`
/// - 後: [`Opengl32::swap_layers`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32)) -> Result<Reply, End>)]
fn wgl_swap_layer_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, planes): (u32, u32)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    ctx.dll().swap_layers("wglSwapLayerBuffers", aim, planes)?.reply(ctx)
}
