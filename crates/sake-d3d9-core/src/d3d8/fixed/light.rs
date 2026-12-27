//! 光の方法。

use sake_winapi::args::{Bool32, ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Fixed, Fixing, Key, give, read_words, set, state_of};
use crate::common::{DEFAULT_LIGHT, LIGHT, LIGHT_ON};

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
