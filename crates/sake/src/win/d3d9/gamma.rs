//! 表示の濃さの表 (D3DGAMMARAMP): SetGammaRamp と GetGammaRamp。
//!
//! 実機 (guest/d3d9param.golden): 作ったばかりの窓の装置の表は、赤・緑・青のどれも番号そのまま (0 から 255)。据えた表はそのまま読める。
//! 窓の装置の表は画面を変えない。

use crate::guest::Va;
use crate::win::args::{ComObject, Flags, Index};
use super::D3d9;
use super::image::{get_words, put_words};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// D3DGAMMARAMP の語の数 (16 ビットの値が三色の 256 個ずつ)。
pub(super) const RAMP: usize = 384;

/// 作ったばかりの装置の表。
///
/// # 契約
/// - 後: どの色も番号そのままの値 @test(sake::guests d3d9param::the_default_host_matches_windows)
pub(super) fn first_ramp() -> Box<[u32]> {
    // 一語に、隣り合う二つの値が下から並ぶ。
    (0..3).flat_map(|_| (0u32..256).step_by(2)).map(|low| (low | 1) << 16 | low).collect()
}

/// IDirect3DDevice9::SetGammaRamp。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、読めない表なら `End`
/// - 後: 表を覚えて 0 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。装置は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn set_gamma_ramp(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, _flags, ramp): (ComObject, Index, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetGammaRamp";
    ctx.dll().device(API, this.0)?;
    if chain.0 != 0 {
        return Err(unsupported(API, D3d9Case::BackBufferIndex));
    }
    let words: [u32; RAMP] = get_words(ctx, API, ramp.get())?;
    ctx.dll_mut().device_mut(API, this.0)?.gamma = words.into();
    Ok(Reply::Return(0))
}

/// IDirect3DDevice9::GetGammaRamp。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、書けない出力先なら `End`
/// - 後: 覚えた表を書いて 0 @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_gamma_ramp(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetGammaRamp";
    if chain.0 != 0 {
        return Err(unsupported(API, D3d9Case::BackBufferIndex));
    }
    let words = ctx.dll().device(API, this.0)?.gamma.clone();
    put_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(0))
}
