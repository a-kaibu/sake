//! IDirectDrawGammaControl — 主面の、画面の明るさの表。
//!
//! 実機: どの面からも得られるが、表を読み書きできるのは主面だけで、旗も 0 だけを受け取る (guest/ddgamma.golden)。決めた表は同じ主面で読み直せて、主面を作り直すと画面の表に戻る (guest/ddramp.golden)。

use sake_ddraw_core::palette;
use sake::guest::Va;
use sake_save::Save;
use super::api::surface_mut;
use sake::win::args::{ComObject, Flags};
use super::api::{DD_OK, E_INVALIDARG, read_in, surface, write_out};
use super::screen::present;
use super::{DDSCAPS_PRIMARYSURFACE, Ddraw};
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;

/// 面の IDirectDrawGammaControl と、それで決めた表。
#[derive(Debug, Default, Save)]
pub(crate) struct Gamma {
    /// インターフェイス。
    pub(crate) face: Option<u32>,
    /// この主面に SetGammaRamp で決めた表 (赤・緑・青の 256 語ずつ)。
    pub(crate) ramp: Option<Vec<u8>>,
}

impl Gamma {
    /// まだ問い合わせも表も無い。
    pub(crate) const NONE: Gamma = Gamma { face: None, ramp: None };
}

/// 表の大きさ: 赤・緑・青の 256 語ずつ。
const RAMP_LEN: u32 = 0x600;

/// 明るさを変えない表。
///
/// # 契約
/// - 後: 番目 `at` が [`palette::identity_level`] の [`RAMP_LEN`] バイト @test(sake::guests ddgamma::the_default_host_matches_windows)
fn identity() -> Vec<u8> {
    (0..RAMP_LEN).map(palette::identity_level).collect()
}

/// 面 `this` が、旗 `flags` で表を扱えるか。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 主面で、旗が 0 なら真 @test(sake::guests ddgamma::the_default_host_matches_windows)
fn adjustable(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, flags: u32) -> Result<bool, End> {
    Ok(surface(ctx.dll(), api, this)?.is(DDSCAPS_PRIMARYSURFACE) && flags == 0)
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: 主面なら、この面に [`set_gamma_ramp`] で決めた表 (まだなら明るさを変えない表) を書いて DD_OK。主面でない、旗が 0 でない、NULL の出力先なら E_INVALIDARG @test(sake::guests ddgamma::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_gamma_ramp(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawGammaControl::GetGammaRamp";
    if !adjustable(ctx, API, this.0, flags.0)? || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let ramp = match &surface(ctx.dll(), API, this.0)?.gamma.ramp {
        Some(ramp) => ramp.clone(),
        None => identity(),
    };
    write_out(ctx, API, out.get(), &ramp)?;
    Ok(Reply::Return(DD_OK))
}

/// 表は主面に持つ。排他の協調レベルの主面の画素は、この表に通って画面に出る。
///
/// # 契約
/// - 拒む: 面でないか、読めない表なら `End`
/// - 後: 主面で旗が 0 なら DD_OK。NULL でなければ、その表を面に決めて画面を出し直す。主面でない、旗が 0 でないなら E_INVALIDARG @test(sake::guests ddramp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn set_gamma_ramp(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, ramp): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawGammaControl::SetGammaRamp";
    if !adjustable(ctx, API, this.0, flags.0)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if ramp.get() != 0 {
        let table = read_in(ctx, API, ramp.get(), RAMP_LEN)?;
        surface_mut(ctx.dll_mut(), API, this.0)?.gamma.ramp = Some(table);
        present(ctx, this.0)?;
    }
    Ok(Reply::Return(DD_OK))
}
