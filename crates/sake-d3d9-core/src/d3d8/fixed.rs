//! 固定の計算の状態を据えて読む方法: 変換の行列、材質、光、切り取りの面、ビューポート、パレット。
//!
//! 実機 (guest/d3d8state.golden): 変換の番号は D3DTS_VIEW・D3DTS_PROJECTION・D3DTS_TEXTURE0 から 7・D3DTS_WORLDMATRIX(0 から 255)。
//! MultiplyTransform は渡した行列を今の行列の左から掛ける。点けただけの光は既定の平行光で、点いている印は 0x80。

use sake_raster::geom::Size;
use sake_ordered::BTreeMap;
use sake_raster::fixed3d::mat_mul;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::cases::D3d8Case;
use super::words::{read_words, write_words};
use super::device::settled_view;
use super::block::Block;
use super::shader::VertexShader;
use super::state::{Fixed, Key, State};
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL, is_transform};

mod light;
mod palette;
#[cfg(test)]
pub(crate) mod tests;

use super::cursor::CursorHandle;
pub use self::light::{get_light, get_light_enable, light_enable, set_light};
pub use self::palette::{get_current_texture_palette, get_palette_entries, set_current_texture_palette, set_palette_entries};

/// 切り取りの面の数 (実機が受けた番号)。
const PLANES: u32 = 7;

/// 装置の、固定の計算の方法が読み書きする所。
pub struct Parts<'a> {
    /// 番号のある状態。
    pub state: &'a mut State,
    /// D3DCLIPSTATUS8 の二つの語。
    pub clip_status: &'a mut [u32; 2],
    /// 番号からパレットへ。
    pub palettes: &'a mut BTreeMap<u32, Vec<u32>>,
    /// 番号から頂点シェーダーへ。
    pub vertex_shaders: &'a mut BTreeMap<u32, VertexShader>,
    /// 番号から画素シェーダーのコードの語へ。
    pub pixel_shaders: &'a mut BTreeMap<u32, Vec<u32>>,
    /// 据えた D3DGAMMARAMP。
    pub gamma: &'a mut Option<Vec<u8>>,
    /// 今の描く先のオブジェクト。
    pub target: &'a mut u32,
    /// 今の深度の面のオブジェクト。
    pub depth: &'a mut Option<u32>,
    /// 作った IDirect3D8。
    pub factory: u32,
    /// CreateDevice の引数 (アダプター、装置の種類、窓、動きの旗)。
    pub creation: [u32; 4],
    /// 番号から状態の塊へ。
    pub blocks: &'a mut BTreeMap<u32, Block>,
    /// BeginScene と EndScene の間か。
    pub drawing: &'a mut bool,
    /// Reset に失敗して失われたか。
    pub lost: bool,
    /// 装置のマウスの印。
    pub cursor: &'a mut Option<CursorHandle>,
}

/// 装置を持ちうる、オブジェクトの種類。
pub trait Deviced: Sized {
    /// IDirect3DDevice8 ならその中身。
    fn device(&mut self) -> Option<Parts<'_>>;

    /// 表 `objects` の面 `at` の大きさ。
    fn extent(objects: &Table<Self>, at: u32) -> Option<Size<u32>>;
}

/// この方法の借りる状態。
pub struct Devices<'a, K> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<K>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない使い方で止まる。
fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// 装置 `this`。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `NotDirect3dObject` で止まる
/// - 後: 装置の中身 @test(sake_d3d9_core::d3d8::fixed::tests::other_objects_stop)
pub(super) fn device<K: Deviced>(objects: &mut Table<K>, this: ComObject) -> Result<Parts<'_>, Halt> {
    objects.get_mut(&this.0).and_then(|object| object.kind.device()).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))
}

/// 装置の状態 `state` の `key` に `words` を据えて D3D_OK。
fn set(state: &mut State, key: Fixed, words: Vec<u32>) -> Answer {
    state.set_fixed(key, words);
    Answer::new(D3D_OK)
}

/// 状態 `key` の今の値を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けなければ止まる
/// - 後: 値を書いて D3D_OK。初めの無い状態を据えていなければ何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::an_unset_light_is_invalid)
fn give<K: Deviced>(state: Devices<'_, K>, this: ComObject, key: Fixed, out: Va) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let Some(words) = device(objects, this)?.state.value(Key::from(key)) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら止まる
/// - 後: 行列を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
pub fn set_transform<K: Deviced>(state: Devices<'_, K>, (this, index, matrix): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if !is_transform(index.0) {
        return Err(refused(D3d8Case::StateNumber));
    }
    let words: [u32; 16] = read_words(&mut guest, matrix)?;
    Ok(set(device.state, Fixed::Transform(index.0), words.to_vec()))
}

/// IDirect3DDevice8::MultiplyTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、変換でない番号、読めない行列なら止まる
/// - 後: 渡した行列と今の行列の積を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::multiplying_keeps_the_order)
pub fn multiply_transform<K: Deviced>(state: Devices<'_, K>, (this, index, matrix): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if !is_transform(index.0) {
        return Err(refused(D3d8Case::StateNumber));
    }
    let given = read_words(&mut guest, matrix)?;
    let now = std::array::from_fn(|at| device.state.word(Key::Transform(index.0), at));
    Ok(set(device.state, Fixed::Transform(index.0), mat_mul(&given, &now).to_vec()))
}

/// IDirect3DDevice8::GetTransform。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 行列を書いて D3D_OK。変換でない番号は何も書かず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::a_transform_comes_back)
pub fn get_transform<K: Deviced>(state: Devices<'_, K>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if !is_transform(index.0) {
        return Ok(Answer::new(INVALIDCALL));
    }
    let matrix: [u32; 16] = std::array::from_fn(|at| device.state.word(Key::Transform(index.0), at));
    write_words(&mut guest, out, &matrix)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない材質なら止まる
/// - 後: 材質を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn set_material<K: Deviced>(state: Devices<'_, K>, (this, material): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let words: [u32; 17] = read_words(&mut guest, material)?;
    Ok(set(device.state, Fixed::Material, words.to_vec()))
}

/// IDirect3DDevice8::GetMaterial。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 材質を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_material<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Material, out)
}

/// IDirect3DDevice8::SetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、読めない面なら止まる
/// - 後: 切り取りの面を据えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn set_clip_plane<K: Deviced>(state: Devices<'_, K>, (this, index, plane): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    if index.0 >= PLANES {
        return Err(refused(D3d8Case::PlaneIndex));
    }
    let words: [u32; 4] = read_words(&mut guest, plane)?;
    Ok(set(device.state, Fixed::Plane(index.0), words.to_vec()))
}

/// IDirect3DDevice8::GetClipPlane。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない番号、書けない出力先なら止まる
/// - 後: 切り取りの面を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_clip_plane<K: Deviced>(state: Devices<'_, K>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    device(&mut *state.objects, this)?;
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
pub fn set_clip_status<K: Deviced>(state: Devices<'_, K>, (this, status): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    *device.clip_status = read_words(&mut guest, status)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetClipStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 覚えた二つの語 (初めは 0 と全ての桁) を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::the_other_values_come_back)
pub fn get_clip_status<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    write_words(&mut guest, out, device(objects, this)?.clip_status)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないビューポートなら止まる
/// - 後: ビューポートを据えて D3D_OK。描く先の外へ出れば何も変えず INVALIDCALL @test(sake_d3d9_core::d3d8::fixed::tests::a_viewport_outside_the_target_is_invalid)
pub fn set_viewport<K: Deviced>(state: Devices<'_, K>, (this, view): (ComObject, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let target = *device(objects, this)?.target;
    let extent = K::extent(objects, target).ok_or_else(|| refused(D3d8Case::NotDirect3dObject))?;
    let words = read_words(&mut guest, view)?;
    let Some(view) = settled_view(words, extent) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    Ok(set(device(objects, this)?.state, Fixed::Viewport, view.to_vec()))
}

/// IDirect3DDevice8::GetViewport。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: ビューポートを書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::a_viewport_outside_the_target_is_invalid)
pub fn get_viewport<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Viewport, out)
}
