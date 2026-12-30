//! ビューポート、変換、レンダーステート、シーン、描画先の問い合わせ。

use sake_num::Clamped;
use sake_raster::fixed3d::mat_mul;
use sake_raster::geom::Size;
use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::broken;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_SCENE_IN_SCENE, D3DERR_SCENE_NOT_IN_SCENE, DD_OK, E_INVALIDARG};
use crate::states::state_default;
use crate::view::fits;


/// ビューポート (x・y・幅・高さ・minz・maxz) の 24 バイトを書いて DD_OK (d3d7vp.golden)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_viewport(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let viewport = state.table.device7(this.0)?.viewport;
    state.put_words(out, &viewport)?;
    Ok(Answer::new(DD_OK))
}

/// NULL か、描画先からはみ出すビューポート (幅・高さ 0 は入る) なら E_INVALIDARG。さもなければ写して DD_OK (d3d7vp.golden)。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_viewport(mut state: Surfaces<'_>, (this, viewport): (ComObject, Va)) -> Result<Answer, Halt> {
    let target = state.table.device7(this.0)?.surface;
    if viewport.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let values: [u32; 6] = state.words(viewport)?;
    let plane = state.table.surface(target)?.plane;
    let [x, y, width, height, ..] = values;
    if !fits([x, y, width, height], Size { width: plane.width(), height: plane.height() }) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.table.device7_mut(this.0)?.viewport = values;
    Ok(Answer::new(DD_OK))
}

/// 種類 1 から 6 なら行列を写す。どんな種類でも DD_OK (実機は未知の種類の書き込みを拒まない — d3d7vp.golden の settr-99・settr-0・settr-256)。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_transform(mut state: Surfaces<'_>, (this, kind, matrix): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    let values: [u32; 16] = state.words(matrix)?;
    if (1..=6).contains(&kind.0)
        && let Some(slot) = state.table.device7_mut(this.0)?.transforms.get_mut(usize::clamped(kind.0))
    {
        *slot = values;
    }
    Ok(Answer::new(DD_OK))
}

/// 種類 1 から 6 なら行列 (ビットそのまま) を書いて DD_OK、それ以外の種類なら E_INVALIDARG (d3d7vp.golden)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_transform(mut state: Surfaces<'_>, (this, kind, matrix): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let device = state.table.device7(this.0)?;
    if !(1..=6).contains(&kind.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let values = *device.transforms.get(usize::clamped(kind.0)).ok_or(broken("変換の種類の番号"))?;
    state.put_words(matrix, &values)?;
    Ok(Answer::new(DD_OK))
}

/// 種類 1 から 6 なら行列を 引数×現在 の積で更新して DD_OK。各演算を単精度で丸めながら左から順に足す (実機: d3d7xform.golden)。
///
/// # Errors
///
/// 装置でないか、NULL か読めない行列なら扱わない使い方。
pub fn multiply_transform(mut state: Surfaces<'_>, (this, kind, matrix): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    if matrix.get() == 0 {
        return Err(Halt::Refused(DdrawCase::NullMatrix.into()));
    }
    state.table.device7(this.0)?;
    if !(1..=6).contains(&kind.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let arg: [u32; 16] = state.words(matrix)?;
    let Some(current) = state.table.device7_mut(this.0)?.transforms.get_mut(usize::clamped(kind.0)) else { return Ok(Answer::new(E_INVALIDARG)) };
    *current = mat_mul(&arg, current);
    Ok(Answer::new(DD_OK))
}

/// 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK。
///
/// # Errors
///
/// 測った仕組みの装置でなければ扱わない使い方。
pub fn set_render_state(state: Surfaces<'_>, (this, kind, value): (ComObject, ValueType, Number)) -> Result<Answer, Halt> {
    let rasterizer = state.table.measured7(this.0)?.rasterizer;
    let index = usize::clamped(kind.0);
    if index >= 256 {
        // 実機: 表より大きいステートへの書き込みは無視して DD_OK (d3d7dev.golden の set999)。
        return Ok(Answer::new(DD_OK));
    }
    if state_default(rasterizer, index).is_none() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let device = state.table.any_device7_mut(this.0)?;
    if let Some(recording) = device.recording.as_mut() {
        // 実機: 録画の間は装置に効かずブロックにだけ録られる (d3d7sb.golden の sb-mid — 録画の最中も 0)
        if let Some((_, slot)) = recording.iter_mut().find(|(at, _)| *at == kind.0) {
            *slot = value.0;
        } else {
            recording.push((kind.0, value.0));
        }
        return Ok(Answer::new(DD_OK));
    }
    let slot = device.states.get_mut(index).ok_or(broken("レンダーステートの番号"))?;
    *slot = value.0;
    Ok(Answer::new(DD_OK))
}

/// 有効なステートなら値を書いて DD_OK。無効なステートと 256 以上は E_INVALIDARG (d3d7dev.golden の rgb rs*)。
///
/// # Errors
///
/// 測った仕組みの装置でないか、書けない出力先なら扱わない使い方。
pub fn get_render_state(mut state: Surfaces<'_>, (this, kind, out): (ComObject, ValueType, Va)) -> Result<Answer, Halt> {
    let index = usize::clamped(kind.0);
    let device = state.table.measured7(this.0)?;
    if state_default(device.rasterizer, index).is_none() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let value = device.states.get(index).copied().ok_or(broken("レンダーステートの番号"))?;
    state.put(out, &value.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

/// シーンを出入りする呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// BeginScene。
    Begin,
    /// EndScene。
    End,
}

/// シーンの中か `inside` から、`turn` の後にシーンの中かと、答え。
///
/// # 契約
/// - 後: 中と外が変わるなら DD_OK、変わらなければ D3DERR_SCENE_IN_SCENE か D3DERR_SCENE_NOT_IN_SCENE。いつも呼び出しの側になる @kani(ddraw_scenes_open_and_close) @test(sake::guests d3d7draw::the_default_host_matches_windows)
#[must_use]
pub const fn scene(inside: bool, turn: Turn) -> (bool, u32) {
    let begin = matches!(turn, Turn::Begin);
    let answer = match (inside, begin) {
        (true, true) => D3DERR_SCENE_IN_SCENE,
        (false, false) => D3DERR_SCENE_NOT_IN_SCENE,
        (true, false) | (false, true) => DD_OK,
    };
    (begin, answer)
}

/// BeginScene か EndScene。
fn switch(state: &mut Surfaces<'_>, this: ComObject, turn: Turn) -> Result<Answer, Halt> {
    state.table.measured7(this.0)?;
    let device = state.table.any_device7_mut(this.0)?;
    let (inside, answer) = scene(device.in_scene, turn);
    device.in_scene = inside;
    Ok(Answer::new(answer))
}

/// シーンの外ならシーンに入って DD_OK。
///
/// # Errors
///
/// 測った仕組みの装置でなければ扱わない使い方。
pub fn begin_scene(mut state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    switch(&mut state, this, Turn::Begin)
}

/// シーンの中ならシーンを出て DD_OK。
///
/// # Errors
///
/// 測った仕組みの装置でなければ扱わない使い方。
pub fn end_scene(mut state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    switch(&mut state, this, Turn::End)
}

/// 描画先の面の参照を一つ増やして書き、DD_OK (d3d7draw.golden の getrt)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_render_target(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let target = state.table.device7(this.0)?.surface;
    state.lend(out, ComObject(target))?;
    Ok(Answer::new(DD_OK))
}

/// この装置を作った IDirect3D7 のオブジェクトを書いて DD_OK (実機: d3d7misc.golden の gd3d-same)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_direct3d(mut state: Surfaces<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let d3d = state.table.device7(this.0)?.d3d;
    state.lend(out, ComObject(d3d))?;
    Ok(Answer::new(DD_OK))
}

/// パスの数 1 を書いて DD_OK (実機: d3d7misc.golden の vd — 既定の状態では 1 パス)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn validate_device(mut state: Surfaces<'_>, (this, passes): (ComObject, Va)) -> Result<Answer, Halt> {
    state.table.device7(this.0)?;
    state.put(passes, &1_u32.to_le_bytes())?;
    Ok(Answer::new(DD_OK))
}

#[cfg(kani)]
mod proofs;
