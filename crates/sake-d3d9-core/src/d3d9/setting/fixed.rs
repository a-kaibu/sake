//! 固定の計算の状態: 変換の行列・材質・光。切り取りの面・視野・パレットは [`super::pipeline`]。
//!
//! 実機 (guest/d3d9param.golden): 値は確かめずに覚える。据えていない光を読むと D3DERR_INVALIDCALL で、点けるか消すだけで既定の平行光が
//! 据わる。点いている印は 0x80。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_raster::fixed3d::mat_mul;
use sake_winapi::args::{Bool32, ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::set_value;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, DEFAULT_LIGHT, INVALIDCALL, LIGHT, LIGHT_ON, is_transform};
use crate::d3d9::calling::{Calling, device, read_words, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::state::Key;

#[cfg(test)]
mod tests;

/// 装置 `this` の状態 `key` に、`from` から読んだ `N` 語を据える。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら止まる
/// - 後: 値は読んだ語で、答えは D3D_OK @test(tests::states_read_back_what_was_set)
/// - 失敗: 変えうる objects — 値を置いた後で止まる
pub(super) fn adopt<const N: usize>(state: Calling<'_>, this: u32, key: Key, from: Va) -> Result<(u32, Cleanup<Va>), Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this)?;
    let words: [u32; N] = read_words(&mut guest, from)?;
    Ok((D3D_OK, set_value(objects, this, key, words.as_slice().into())?))
}

/// 装置 `this` の状態 `key` の今の値を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 値を書いて D3D_OK。据えていなければ何も書かず INVALIDCALL @test(tests::states_read_back_what_was_set)
pub(super) fn show(state: Calling<'_>, this: u32, key: Key, out: Va) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Some(words) = device(objects, this)?.state.value(key) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    write_words(&mut guest, out, words)?;
    Ok(Answer::new(D3D_OK))
}

/// 変換の番号 `index` の状態。
///
/// # 契約
/// - 拒む: Direct3D 9 に無い番号なら止まる
/// - 後: その番号の行列の状態 @test(tests::transforms_multiply_from_the_left)
fn matrix(index: u32) -> Result<Key, Halt> {
    if is_transform(index) { Ok(Key::Transform(index)) } else { Err(refused(D3d9Case::TransformState)) }
}

/// IDirect3DDevice9::SetTransform の、答えと返すもの。
pub struct SetTransform;

impl Reclaiming for SetTransform {
    type Args = (ComObject, Index, Va);
    type State<'a> = Calling<'a>;

    fn run(state: Calling<'_>, (this, index, from): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        adopt::<16>(state, this.0, matrix(index.0)?, from)
    }
}

/// IDirect3DDevice9::GetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い変換の番号、書けない出力先なら止まる
/// - 後: 番号の行列 (設定していなければ単位行列) @test(tests::transforms_multiply_from_the_left)
pub fn get_transform(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    show(state, this.0, matrix(index.0)?, out)
}

/// IDirect3DDevice9::MultiplyTransform の、答えと返すもの。渡した行列を今の行列の左から掛ける。
pub struct MultiplyTransform;

impl Reclaiming for MultiplyTransform {
    type Args = (ComObject, Index, Va);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::MultiplyTransform。
    ///
    /// # 契約
    /// - 拒む: 装置でない、無い変換の番号、読めない行列、ブロックの記録中なら止まる
    /// - 後: 番号の行列は (渡した行列)×(今の行列) で、掛けて足すごとに単精度に丸めた @test(tests::transforms_multiply_from_the_left)
    /// - 失敗: 変えうる objects — 値を置いた後で止まる
    fn run(state: Calling<'_>, (this, index, from): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        let key = matrix(index.0)?;
        let now_state = &device(objects, this.0)?.state;
        let now = now_state.words(key).ok_or(Halt::Broken(Broken::State("十六語でない変換の行列")))?;
        if now_state.recording.is_some() {
            return Err(refused(D3d9Case::RecordingCall));
        }
        let given = read_words(&mut guest, from)?;
        Ok((D3D_OK, set_value(objects, this.0, key, mat_mul(&given, &now).as_slice().into())?))
    }
}

/// 状態を `N` 語で据える、番号の無い方法。
pub trait Plain {
    /// 据える状態。
    fn key(index: u32) -> Key;
}

/// 材質。
pub struct Material;

impl Plain for Material {
    fn key(_: u32) -> Key {
        Key::Material
    }
}

/// IDirect3DDevice9::SetMaterial と、番号の無い状態を `N` 語で据える方法の、答えと返すもの。
pub struct SetWords<P, const N: usize>(PhantomData<P>);

impl<P: Plain, const N: usize> Reclaiming for SetWords<P, N> {
    type Args = (ComObject, Va);
    type State<'a> = Calling<'a>;

    fn run(state: Calling<'_>, (this, from): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        adopt::<N>(state, this.0, P::key(0), from)
    }
}

/// IDirect3DDevice9::GetMaterial と、番号の無い状態を読む方法。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 今の値 (設定していなければ初めの値) @test(tests::states_read_back_what_was_set)
pub fn get_words<P: Plain>(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    show(state, this.0, P::key(0), out)
}

/// IDirect3DDevice9::SetLight の、答えと返すもの。
pub struct SetLight;

impl Reclaiming for SetLight {
    type Args = (ComObject, Index, Va);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetLight。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読めない光なら止まる
    /// - 後: 光は渡した語のまま。初めて据えた光は消えていて、前に据えた光の点き方は変わらない @test(tests::a_light_is_off_until_enabled)
    /// - 失敗: 変えうる objects — 値を置いた後で止まる
    fn run(state: Calling<'_>, (this, index, light): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        let known = device(objects, this.0)?.state.value(Key::LightOn(index.0)).is_some();
        let (answer, mut cleanup) = adopt::<LIGHT>(Calling { objects: &mut *objects, guest: guest.reborrow() }, this.0, Key::Light(index.0), light)?;
        if !known {
            cleanup.append(set_value(objects, this.0, Key::LightOn(index.0), 0.into())?);
        }
        Ok((answer, cleanup))
    }
}

/// IDirect3DDevice9::GetLight。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 据えた光。据えても点けてもいなければ何も書かず INVALIDCALL @test(tests::a_light_is_off_until_enabled)
pub fn get_light(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    show(state, this.0, Key::Light(index.0), out)
}

/// IDirect3DDevice9::LightEnable の、答えと返すもの。
pub struct LightEnable;

impl Reclaiming for LightEnable {
    type Args = (ComObject, Index, Bool32);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::LightEnable。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 光は 0 でない `enable` で点き、0 で消える。据えていない光には既定の平行光が据わる @test(tests::a_light_is_off_until_enabled)
    /// - 失敗: 変えうる objects — 値を置いた後で止まる
    fn run(state: Calling<'_>, (this, index, enable): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let objects = state.objects;
        let mut cleanup = Cleanup::default();
        if device(objects, this.0)?.state.value(Key::Light(index.0)).is_none() {
            cleanup.append(set_value(objects, this.0, Key::Light(index.0), DEFAULT_LIGHT.as_slice().into())?);
        }
        let mark = if enable.0 == 0 { 0 } else { LIGHT_ON };
        cleanup.append(set_value(objects, this.0, Key::LightOn(index.0), mark.into())?);
        Ok((D3D_OK, cleanup))
    }
}

/// IDirect3DDevice9::GetLightEnable。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 点いていれば 0x80、消えていれば 0。据えても点けてもいなければ何も書かず INVALIDCALL @test(tests::a_light_is_off_until_enabled)
pub fn get_light_enable(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    show(state, this.0, Key::LightOn(index.0), out)
}
