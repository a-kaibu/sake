//! 描画の形 (gdi32 の `SetGraphicsMode`・`GetGraphicsMode`, guest/gfxmode.golden)。
//!
//! DC の描画の形は作ったときの GM_COMPATIBLE のまま。体験版 4025 は描く先の DC にこの形を指す。

use crate::win::args::{Hdc, Number};
use crate::win::cases::Gdi32Case;
use super::api::dc_ref_of;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;

/// 描画の形の関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "SetGraphicsMode", typed set_graphics_mode),
    api!(Gdi32, "GetGraphicsMode", typed get_graphics_mode),
];

/// GM_COMPATIBLE: 世界の変換の無い描画の形。DC の描画の形はいつもこれ ([`graphics_step`] が GM_ADVANCED を拒む)。
pub(super) const GM_COMPATIBLE: u32 = 1;
/// GM_ADVANCED: 世界の変換のある描画の形。
const GM_ADVANCED: u32 = 2;

/// SetGraphicsMode に渡された形の扱い (Windows 実機 guest/gfxmode.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GraphicsStep {
    /// GM_COMPATIBLE: 前の形 (GM_COMPATIBLE) を返す。
    Compatible,
    /// 範囲の外 (0 と 3 以上): 0 を返し、形を変えない。
    OutOfRange,
}

/// SetGraphicsMode の形を分ける。
///
/// # 契約
/// - 拒む: GM_ADVANCED は `Err(AdvancedGraphics)` @kani(gdi_graphics_step)
/// - 後: GM_COMPATIBLE は `Compatible`、0 と 3 以上は `OutOfRange` @kani(gdi_graphics_step)
///
/// 篩型で絞らない: 形はどの値でも (値で分けるだけ)
pub(super) const fn graphics_step(mode: u32) -> Result<GraphicsStep, Gdi32Case> {
    match mode {
        GM_COMPATIBLE => Ok(GraphicsStep::Compatible),
        GM_ADVANCED => Err(Gdi32Case::AdvancedGraphics),
        _ => Ok(GraphicsStep::OutOfRange),
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、[`graphics_step`] の拒む形なら `Unsupported`
/// - 後: NULL の DC は ERROR_INVALID_PARAMETER で 0。GM_COMPATIBLE は前の形 GM_COMPATIBLE を返す。範囲の外の形は ERROR_INVALID_PARAMETER で 0。どれも DC の形は GM_COMPATIBLE のままで、GM_COMPATIBLE は最後のエラーを変えない (Windows 実機 guest/gfxmode.golden) @test(sake::guests gfxmode::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
fn set_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    const API: &str = "SetGraphicsMode";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    dc_ref_of(ctx.dll(), API, dc.0)?;
    match graphics_step(mode.0).map_err(|case| unsupported(API, case))? {
        GraphicsStep::Compatible => Ok(Reply::Return(GM_COMPATIBLE)),
        GraphicsStep::OutOfRange => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドルなら `Unsupported`
/// - 後: NULL の DC は 0、他は DC の形 GM_COMPATIBLE。どちらも最後のエラーは変えない (Windows 実機 guest/gfxmode.golden) @test(sake::guests gfxmode::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_graphics_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    if dc.0 == 0 {
        return Ok(Reply::Return(0));
    }
    dc_ref_of(ctx.dll(), "GetGraphicsMode", dc.0)?;
    Ok(Reply::Return(GM_COMPATIBLE))
}

#[cfg(kani)]
mod proofs;
