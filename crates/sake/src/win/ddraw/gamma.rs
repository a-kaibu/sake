//! IDirectDrawGammaControl — 主面の、画面の明るさの表。
//!
//! 実機: どの面からも得られるが、表を読み書きできるのは主面だけで、旗も 0 だけを受け取る (guest/ddgamma.golden)。

use super::api::{DD_OK, E_INVALIDARG, read_in, surface, write_out};
use super::{DDSCAPS_PRIMARYSURFACE, Ddraw};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::Reply;
use crate::win::ctx::Ctx;

/// 表の大きさ: 赤・緑・青の 256 語ずつ。
const RAMP_LEN: u32 = 0x600;

/// 明るさを変えない表。
///
/// # 契約
/// - 後: 番目 `at` が [`level`] の [`RAMP_LEN`] バイト @test(sake::guests ddgamma::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn() -> Vec<u8>)]
fn identity() -> Vec<u8> {
    (0..RAMP_LEN).map(level).collect()
}

/// 明るさを変えない表の `at` 番目のバイト。
///
/// # 契約
/// - 後: 三つの色のどれも、番号 `n` の語が `n * 0x101` になるバイト (上と下のバイトが `n`) @kani(ddraw_identity_ramp)
///
/// 篩型で絞らない: 番目はどの値でも (割るだけ)
#[flux_rs::spec(fn(u32) -> u8)]
pub(super) const fn level(at: u32) -> u8 {
    let [level, ..] = (at >> 1).to_le_bytes();
    level
}

/// 面 `this` が、旗 `flags` で表を扱えるか。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 主面で、旗が 0 なら真 @test(sake::guests ddgamma::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32, u32) -> Result<bool, End>)]
fn adjustable(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, flags: u32) -> Result<bool, End> {
    Ok(surface(ctx.dll(), api, this)?.is(DDSCAPS_PRIMARYSURFACE) && flags == 0)
}

/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: 主面なら明るさを変えない表を書いて DD_OK ([`set_gamma_ramp`] がほかの表を受け取らない)。主面でない、旗が 0 でない、NULL の出力先なら E_INVALIDARG @test(sake::guests ddgamma::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_gamma_ramp(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawGammaControl::GetGammaRamp";
    if !adjustable(ctx, API, this, flags)? || out == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_out(ctx, API, out, &identity())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 面でないか、読めない表か、明るさを変える表なら `End`
/// - 後: 主面で、NULL か明るさを変えない表なら DD_OK。主面でない、旗が 0 でないなら E_INVALIDARG @test(sake::guests ddgamma::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_gamma_ramp(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, ramp): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectDrawGammaControl::SetGammaRamp";
    if !adjustable(ctx, API, this, flags)? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if ramp != 0 && read_in(ctx, API, ramp, RAMP_LEN)? != identity() {
        return Err(unsupported(API, DdrawCase::ChangedGamma));
    }
    Ok(Reply::Return(DD_OK))
}
