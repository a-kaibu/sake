//! 固定の計算の状態を据えて読む方法: 変換の行列、材質、光、切り取りの面、ビューポート、パレット。
//!
//! 実機 (guest/d3d8state.golden): 変換の番号は D3DTS_VIEW・D3DTS_PROJECTION・D3DTS_TEXTURE0 から 7・D3DTS_WORLDMATRIX(0 から 255)。
//! MultiplyTransform は渡した行列を今の行列の左から掛ける。点けただけの光は既定の平行光で、点いている印は 0x80。

use sake_ordered::BTreeMap;
use sake_raster::fixed3d::mat_mul;
use sake_winapi::args::{Bool32, ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::device::{Extent, settled_view};
use super::state::{Fixed, Key, State};
use crate::common::{D3D_OK, DEFAULT_LIGHT, INVALIDCALL, LIGHT, LIGHT_ON, is_transform};

mod palette;
#[cfg(test)]
mod tests;

pub use self::palette::{get_current_texture_palette, get_palette_entries, set_current_texture_palette, set_palette_entries};

/// 切り取りの面の数 (実機が受けた番号)。
const PLANES: u32 = 7;

/// 装置を番地で引き、固定の計算の状態を持つ所を貸す。どれも IDirect3DDevice8 でない番地は `None`。
pub trait Devices {
    /// 番地 `at` の装置の番号のある状態。
    fn state(&self, at: u32) -> Option<&State>;

    /// [`Devices::state`] を書き換えられる形で。
    fn state_mut(&mut self, at: u32) -> Option<&mut State>;

    /// D3DCLIPSTATUS8 の二つの語。
    fn clip_status(&mut self, at: u32) -> Option<&mut [u32; 2]>;

    /// 番号からパレットへ。
    fn palettes(&mut self, at: u32) -> Option<&mut BTreeMap<u32, Vec<u32>>>;

    /// 今の描く先の大きさ。
    fn target_extent(&self, at: u32) -> Option<Extent>;
}

/// この方法の借りる状態。
pub struct Fixing<'a> {
    /// 装置。
    pub devices: &'a mut dyn Devices,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 装置 `this` の状態。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `NotDirect3dObject` で止まる
/// - 後: 装置の状態 @test(sake_d3d9_core::d3d8::fixed::tests::other_objects_stop)
fn state_of(devices: &dyn Devices, this: ComObject) -> Result<&State, Halt> {
    devices.state(this.0).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// [`state_of`] を書き換えられる形で。
fn state_to_change(devices: &mut dyn Devices, this: ComObject) -> Result<&mut State, Halt> {
    devices.state_mut(this.0).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// `from` の `N` 語を読む。
///
/// # 契約
/// - 拒む: 読めなければ `UnreadableArgs` で止まる
/// - 後: 小さい方からのバイトの並びの語 @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
fn read_words<const N: usize>(guest: &mut Guest<'_>, from: Va) -> Result<[u32; N], Halt> {
    let mut words = [0; N];
    let mut at = from.get();
    for word in &mut words {
        *word = u32::from_le_bytes(guest.read(Va::new(at)).map_err(|_| refused(D3d8Case::UnreadableArgs))?);
        at = at.wrapping_add(4);
    }
    Ok(words)
}

/// `words` を小さい方からのバイトの並びで `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `UnwritableOut` で止まる (何も書かない)
/// - 後: 書いた @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
fn write_words(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<(), Halt> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    guest.write(out, &bytes).map_err(|_| refused(D3d8Case::UnwritableOut))
}

/// 装置 `this` の状態 `key` に `words` を据えて D3D_OK。
fn set(devices: &mut dyn Devices, this: ComObject, key: Fixed, words: Vec<u32>) -> Result<Answer, Halt> {
    state_to_change(devices, this)?.set_fixed(key, words);
    Ok(Answer::new(D3D_OK))
}

/// 状態 `key` の今の値を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ止まる
/// - 後: 値を書いて D3D_OK。初めの無い状態を据えていなければ何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::an_unset_light_is_invalid)
fn give(state: Fixing<'_>, this: ComObject, key: Fixed, out: Va) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    let Some(words) = state_of(devices, this)?.value(Key::from(key)).map(<[u32]>::to_vec) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら止まる
/// - 後: 行列を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
pub fn set_transform(state: Fixing<'_>, (this, index, matrix): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    state_of(devices, this)?;
    if !is_transform(index.0) {
        return Err(refused(D3d8Case::StateNumber));
    }
    let words: [u32; 16] = read_words(&mut guest, matrix)?;
    set(devices, this, Fixed::Transform(index.0), words.to_vec())
}

/// IDirect3DDevice8::MultiplyTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら止まる
/// - 後: 渡した行列と今の行列の積を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::multiplying_keeps_the_order)
pub fn multiply_transform(state: Fixing<'_>, (this, index, matrix): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    state_of(devices, this)?;
    if !is_transform(index.0) {
        return Err(refused(D3d8Case::StateNumber));
    }
    let given = read_words(&mut guest, matrix)?;
    let held = state_of(devices, this)?;
    let now = std::array::from_fn(|at| held.word(Key::Transform(index.0), at));
    set(devices, this, Fixed::Transform(index.0), mat_mul(&given, &now).to_vec())
}

/// IDirect3DDevice8::GetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 行列を書いて D3D_OK。変換でない番号は何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
pub fn get_transform(state: Fixing<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    let held = state_of(devices, this)?;
    if !is_transform(index.0) {
        return Ok(Answer::new(INVALIDCALL));
    }
    let matrix: [u32; 16] = std::array::from_fn(|at| held.word(Key::Transform(index.0), at));
    write_words(&mut guest, out, &matrix)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない材質なら止まる
/// - 後: 材質を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn set_material(state: Fixing<'_>, (this, material): (ComObject, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    state_of(devices, this)?;
    let words: [u32; 17] = read_words(&mut guest, material)?;
    set(devices, this, Fixed::Material, words.to_vec())
}

/// IDirect3DDevice8::GetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 材質を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_material(state: Fixing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Material, out)
}

/// IDirect3DDevice8::SetLight。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない光なら止まる
/// - 後: 光を据えて D3D_OK。初めて据えた光は消えている @test(sake_d3d9_core::d3d8::fixed::tests::a_new_light_is_off)
pub fn set_light(state: Fixing<'_>, (this, index, light): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    let known = state_of(devices, this)?.value(Key::LightOn(index.0)).is_some();
    let words: [u32; LIGHT] = read_words(&mut guest, light)?;
    let answer = set(devices, this, Fixed::Light(index.0), words.to_vec())?;
    if !known {
        set(devices, this, Fixed::LightOn(index.0), vec![0])?;
    }
    Ok(answer)
}

/// IDirect3DDevice8::GetLight。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 光を書いて D3D_OK。据えても点けてもいない番号は何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::an_unset_light_is_invalid)
pub fn get_light(state: Fixing<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Light(index.0), out)
}

/// IDirect3DDevice8::LightEnable。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 光を点けるか消して D3D_OK。据えていない光は既定の光になる @test(sake_d3d9_core::d3d8::fixed::tests::enabling_makes_a_default_light)
pub fn light_enable(state: Fixing<'_>, (this, index, enable): (ComObject, Index, Bool32)) -> Result<Answer, Halt> {
    let Fixing { devices, .. } = state;
    if state_of(devices, this)?.value(Key::Light(index.0)).is_none() {
        set(devices, this, Fixed::Light(index.0), DEFAULT_LIGHT.to_vec())?;
    }
    set(devices, this, Fixed::LightOn(index.0), vec![if enable.0 == 0 { 0 } else { LIGHT_ON }])
}

/// IDirect3DDevice8::GetLightEnable。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 点いていれば 0x80、消えていれば 0 を書いて D3D_OK。据えても点けてもいない番号は何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::enabling_makes_a_default_light)
pub fn get_light_enable(state: Fixing<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::LightOn(index.0), out)
}

/// IDirect3DDevice8::SetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、読めない面なら止まる
/// - 後: 切り取りの面を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn set_clip_plane(state: Fixing<'_>, (this, index, plane): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    state_of(devices, this)?;
    if index.0 >= PLANES {
        return Err(refused(D3d8Case::PlaneIndex));
    }
    let words: [u32; 4] = read_words(&mut guest, plane)?;
    set(devices, this, Fixed::Plane(index.0), words.to_vec())
}

/// IDirect3DDevice8::GetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、書けない出力先なら止まる
/// - 後: 切り取りの面を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_clip_plane(state: Fixing<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    state_of(state.devices, this)?;
    if index.0 >= PLANES {
        return Err(refused(D3d8Case::PlaneIndex));
    }
    give(state, this, Fixed::Plane(index.0), out)
}

/// IDirect3DDevice8::SetClipStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない引数なら止まる
/// - 後: 二つの語を覚えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn set_clip_status(state: Fixing<'_>, (this, status): (ComObject, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    state_of(devices, this)?;
    let words = read_words(&mut guest, status)?;
    *devices.clip_status(this.0).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))? = words;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetClipStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 覚えた二つの語 (初めは 0 と全ての桁) を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_clip_status(state: Fixing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    let words = *devices.clip_status(this.0).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないビューポートなら止まる
/// - 後: ビューポートを据えて D3D_OK。描く先の外へ出れば何も変えず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::a_viewport_outside_the_target_is_invalid)
pub fn set_viewport(state: Fixing<'_>, (this, view): (ComObject, Va)) -> Result<Answer, Halt> {
    let Fixing { devices, mut guest } = state;
    let extent = devices.target_extent(this.0).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    let words = read_words(&mut guest, view)?;
    let Some(view) = settled_view(words, extent) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    set(devices, this, Fixed::Viewport, view.to_vec())
}

/// IDirect3DDevice8::GetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: ビューポートを書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::a_viewport_outside_the_target_is_invalid)
pub fn get_viewport(state: Fixing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Viewport, out)
}
