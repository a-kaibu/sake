//! IDirectDrawGammaControl — 主面の、画面の明るさの表。
//!
//! 実機: どの面からも得られるが、表を読み書きできるのは主面だけで、旗も 0 だけを受け取る (guest/ddgamma.golden)。決めた表は同じ主面で読み直せて、主面を作り直すと画面の表に戻る (guest/ddramp.golden)。

use sake_ddraw_core::gamma::RAMP_LEN;
use sake::guest::Va;
use super::api::surface_mut;
use sake::win::args::{ComObject, Flags};
use super::api::{DD_OK, E_INVALIDARG, read_in};
use super::screen::present;
use super::Ddraw;
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::win::Reply;
use sake::win::ctx::Ctx;

/// 表は主面に持つ。排他の協調レベルの主面の画素は、この表に通って画面に出る。
///
/// # 契約
/// - 拒む: 面でないか、読めない表なら `End`
/// - 後: 主面で旗が 0 なら DD_OK。NULL でなければ、その表を面に決めて画面を出し直す。主面でない、旗が 0 でないなら E_INVALIDARG @test(sake::guests ddramp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn set_gamma_ramp(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, ramp): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawGammaControl::SetGammaRamp";
    if !ctx.dll().gamma_adjustable(this, flags).map_err(|halt| ended(API, halt))? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if ramp.get() != 0 {
        let table = read_in(ctx, API, ramp.get(), RAMP_LEN)?;
        surface_mut(ctx.dll_mut(), API, this.0)?.gamma.ramp = Some(table);
        present(ctx, this.0)?;
    }
    Ok(Reply::Return(DD_OK))
}
