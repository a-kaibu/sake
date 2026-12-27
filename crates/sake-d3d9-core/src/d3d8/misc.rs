//! 装置の、描く状態に関わらない方法: ガンマの表、GetInfo、ValidateDevice、曲面、走査線、残りの資源。
//!
//! 実機 (guest/d3d8state.golden・d3d8draw.golden)。描画装置は曲面を描けない (D3DCAPS8 の DevCaps に曲面の旗が無い)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Flags, Number, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_core::end::Broken;

use super::cases::D3d8Case;
use super::fixed::{Deviced, Parts, device};
use super::words::write_words;
use crate::common::beam::{Refresh, raster_status};
use crate::common::table::Table;
use crate::d3d9::reset::cooperative_level;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// E_FAIL。
const FAIL: u32 = 0x8000_4005;
/// S_FALSE。
const FALSE: u32 = 1;
/// GetAvailableTextureMem の答え。実機の値は残りのメモリで変わる。DirectX の時代のソフトが大きすぎる数で桁あふれしない 512 MB。
const TEXTURE_MEMORY: u32 = 0x2000_0000;
/// D3DGAMMARAMP のバイト数 (赤・緑・青の 256 語ずつ)。
const GAMMA: usize = 1536;
/// GetInfo の構造体のバイト数の限り。
const INFO_LIMIT: u32 = 0x1000;

/// この方法の借りる状態。
pub struct Odds<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// 今の時刻 (ナノ秒)。
    pub now: u64,
    /// 画面の更新の速さ。
    pub refresh: Refresh,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 装置 `this` だけを確かめて `value` を答える。
fn told<K: Deviced>(objects: &mut Table<K>, this: ComObject, value: u32) -> Result<Answer, Halt> {
    device(objects, this)?;
    Ok(Answer::new(value))
}

/// IDirect3DDevice8::GetAvailableTextureMem。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 0 でない決まったバイト数 @test(tests::the_fixed_answers)
pub fn get_available_texture_mem<K: Deviced>(state: Odds<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    told(state.objects, this, TEXTURE_MEMORY)
}

/// IDirect3DDevice8::ResourceManagerDiscardBytes — 中身はいつもゲストかホストのメモリにあり、捨てる写しは無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: D3D_OK @test(tests::the_fixed_answers)
pub fn resource_manager_discard_bytes<K: Deviced>(state: Odds<'_, K>, (this, _bytes): (ComObject, DataLength)) -> Result<Answer, Halt> {
    told(state.objects, this, D3D_OK)
}

/// IDirect3DDevice8::DeletePatch — 描いた曲面は無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: INVALIDCALL @test(tests::the_fixed_answers)
pub fn delete_patch<K: Deviced>(state: Odds<'_, K>, (this, _handle): (ComObject, Number)) -> Result<Answer, Halt> {
    told(state.objects, this, INVALIDCALL)
}

/// IDirect3DDevice8::DrawRectPatch と DrawTriPatch — 描画装置は曲面を描けない。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: E_FAIL @test(tests::the_fixed_answers)
pub fn draw_patch<K: Deviced>(state: Odds<'_, K>, (this, _handle, _segments, _info): (ComObject, Number, Va, Va)) -> Result<Answer, Halt> {
    told(state.objects, this, FAIL)
}

/// 据えていない D3DGAMMARAMP。
///
/// # 契約
/// - 後: 色ごとに、0 から 255 の番号そのもの @test(tests::a_gamma_ramp_comes_back)
fn plain_ramp() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(GAMMA);
    for _ in 0..3 {
        for value in 0..256u16 {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes
}

/// IDirect3DDevice8::SetGammaRamp — 窓の装置のガンマは画面に効かない。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない引数なら止まる
/// - 後: 表を覚えて 0 @test(tests::a_gamma_ramp_comes_back)
pub fn set_gamma_ramp<K: Deviced>(state: Odds<'_, K>, (this, _flags, ramp): (ComObject, Flags, Va)) -> Result<Answer, Halt> {
    let Odds { objects, mut guest, .. } = state;
    let Parts { gamma, .. } = device(objects, this)?;
    let mut bytes = vec![0; GAMMA];
    guest.read_into(ramp, &mut bytes).map_err(|_| refused(D3d8Case::UnreadableArgs))?;
    *gamma = Some(bytes);
    Ok(Answer::new(0))
}

/// IDirect3DDevice8::GetGammaRamp。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 覚えた表か、番号そのものの表を書いて 0 @test(tests::a_gamma_ramp_comes_back)
pub fn get_gamma_ramp<K: Deviced>(state: Odds<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Odds { objects, mut guest, .. } = state;
    let bytes = device(objects, this)?.gamma.clone().absent_with(Absent::Unset, plain_ramp);
    guest.write(out, &bytes).map_err(|_| refused(D3d8Case::UnwritableOut))?;
    Ok(Answer::new(0))
}

/// IDirect3DDevice8::GetInfo。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの番号、大きすぎる構造体、書けない出力先なら止まる
/// - 後: 構造体に 0 を書いて、0 から 3 は E_FAIL、4 から 7 は S_FALSE @test(tests::info_is_zeroed)
pub fn get_info<K: Deviced>(state: Odds<'_, K>, (this, kind, out, size): (ComObject, ValueType, Va, DataLength)) -> Result<Answer, Halt> {
    let Odds { objects, mut guest, .. } = state;
    device(objects, this)?;
    let answer = match kind.0 {
        0..=3 => FAIL,
        4..=7 => FALSE,
        _ => return Err(refused(D3d8Case::InfoKind)),
    };
    if size.0 > INFO_LIMIT {
        return Err(refused(D3d8Case::InfoKind));
    }
    let len = usize::try_from(size.0).map_err(|_| Halt::Broken(Broken::State("GetInfo の大きさ")))?;
    guest.write(out, &vec![0; len]).map_err(|_| refused(D3d8Case::UnwritableOut))?;
    Ok(Answer::new(answer))
}

/// IDirect3DDevice8::ValidateDevice。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 描く回数 1 を書いて D3D_OK @test(tests::info_is_zeroed)
pub fn validate_device<K: Deviced>(state: Odds<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Odds { objects, mut guest, .. } = state;
    device(objects, this)?;
    write_words(&mut guest, out, &[1])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetRasterStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: `out` に今の時刻の [`raster_status`] を書いて D3D_OK @test(tests::the_raster_follows_the_clock)
pub fn get_raster_status<K: Deviced>(state: Odds<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Odds { objects, now, refresh, mut guest } = state;
    device(objects, this)?;
    let words = raster_status(now, refresh).ok_or(Halt::Broken(Broken::State("画面の更新の速さ")))?;
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::TestCooperativeLevel。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: D3D_OK。Reset に失敗した後は D3DERR_DEVICENOTRESET @test(tests::a_lost_device_is_not_reset)
///
/// # Errors
/// 上の拒む場合。
pub fn test_cooperative_level<K: Deviced>(state: Odds<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(cooperative_level(device(state.objects, this)?.lost)))
}
