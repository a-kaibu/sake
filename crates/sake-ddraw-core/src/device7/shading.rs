//! IDirect3DDevice7 の材料・光・テクスチャの段の状態。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Bool32, ComObject, Index, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::lamps;
use crate::legacy::stage_default_sixth;
use crate::texels::{Put, Stage, texstate_default};

/// Direct3D 6 の装置が受け付けない最初の段の状態 (TEXTURETRANSFORMFLAGS)。
const TRANSFORM_FLAGS: u32 = 24;

/// 材料の 17 個のビットを据えて DD_OK。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_material(mut state: Surfaces<'_>, (this, data): (ComObject, Va)) -> Result<Answer, Halt> {
    let bits = state.words(data)?;
    state.table.device7_mut(this.0)?.material = bits;
    Ok(Answer::new(DD_OK))
}

/// 材料の 17 個のビットを写して DD_OK。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_material(mut state: Surfaces<'_>, (this, data): (ComObject, Va)) -> Result<Answer, Halt> {
    let material = state.table.device7(this.0)?.material;
    state.put_words(data, &material)?;
    Ok(Answer::new(DD_OK))
}

/// 光を据える。方向が零の方向光と、theta が phi より大きいスポットは E_INVALIDARG (d3d7light.golden)。
///
/// # Errors
///
/// 装置でないか、読めない入力なら扱わない使い方。
pub fn set_light(mut state: Surfaces<'_>, (this, index, data): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let bits: [u32; 26] = state.words(data)?;
    if lamps::refused(&bits) {
        state.table.device7(this.0)?;
        return Ok(Answer::new(E_INVALIDARG));
    }
    lamps::set(&mut state.table.device7_mut(this.0)?.lights, index.0, bits);
    Ok(Answer::new(DD_OK))
}

/// 据えた光を写して DD_OK。無ければ零。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_light(mut state: Surfaces<'_>, (this, index, data): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let found = lamps::get(&state.table.device7(this.0)?.lights, index.0).absent(Absent::Unset, [0_u32; 26]);
    state.put_words(data, &found)?;
    Ok(Answer::new(DD_OK))
}

/// 光の番号を灯すか消すかにして DD_OK (d3d7light.golden の en)。
///
/// # Errors
///
/// 装置でなければ扱わない使い方。
pub fn light_enable(state: Surfaces<'_>, (this, index, enable): (ComObject, Index, Bool32)) -> Result<Answer, Halt> {
    lamps::enable(&mut state.table.device7_mut(this.0)?.lights, index.0, enable.0 != 0);
    Ok(Answer::new(DD_OK))
}

/// 灯いていれば 0x80、消えていれば 0 を書いて DD_OK (実機の RGB エミュレーションの値、d3d7light.golden)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_light_enable(mut state: Surfaces<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let lit = lamps::lit(&state.table.device7(this.0)?.lights, index.0);
    state.put_words(out, &[if lit { 0x80 } else { 0 }])?;
    Ok(Answer::new(DD_OK))
}

/// 段のテクスチャのポインタを、参照を一つ増やして書いて DD_OK。据えていなければ 0 (d3d7tex.golden の gettex-default)。
///
/// # Errors
///
/// 装置でないか、書けない出力先なら扱わない使い方。
pub fn get_texture(mut state: Surfaces<'_>, (this, stage, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let textures = &state.table.device7(this.0)?.textures;
    let texture = textures.iter().find(|(at, _)| *at == stage.0).map(|(_, held)| *held);
    match texture {
        Some(texture) => state.lend(out, ComObject(texture))?,
        None => state.put_words(out, &[0])?,
    }
    Ok(Answer::new(DD_OK))
}

/// DD_OK で値は書いたもの、無ければ既定。実機は検査しない — 段 99 もステート 99 も。
///
/// # Errors
///
/// NULL の出力先、測った仕組みの装置でない、書けない出力先なら扱わない使い方。
pub fn get_texture_stage_state(mut state: Surfaces<'_>, (this, stage, index, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Err(Halt::Refused(DdrawCase::NullOut.into()));
    }
    let device = state.table.measured7(this.0)?;
    let value = device
        .texstates
        .iter()
        .find(|(at, state, _)| *at == stage.0 && *state == index.0)
        .map(|(_, _, value)| *value)
        .absent_with(Absent::Unset, || device.early.as_ref().and_then(|_| stage_default_sixth(index.0)).absent_with(Absent::Declined, || texstate_default(Stage { stage: stage.0, state: index.0 })));
    state.put_words(out, &[value])?;
    Ok(Answer::new(DD_OK))
}

/// ステート `index` への書き込みで変わるステート。
///
/// # 契約
/// - 後: ADDRESS (12) は自らと両軸 (13・14)、他は自らだけ (実機: d3d7tss.golden の uvlegacy-u13) @kani(ddraw_stage_writes) @test(ddraw_stage_states_come_back)
#[must_use]
pub const fn written(index: u32) -> [Option<u32>; 3] {
    if index == 12 { [Some(12), Some(13), Some(14)] } else { [Some(index), None, None] }
}

/// DD_OK で値は覚えた。実機は検査しない — 段 99 もステート 99 も DD_OK (d3d7tss.golden)。
///
/// # Errors
///
/// 測った仕組みの装置でないか、Direct3D 6 の装置の TEXTURETRANSFORMFLAGS 以降なら扱わない使い方。
pub fn set_texture_stage_state(state: Surfaces<'_>, (this, stage, index, value): (ComObject, Index, ValueType, Number)) -> Result<Answer, Halt> {
    if state.table.measured7(this.0)?.early.is_some() && index.0 >= TRANSFORM_FLAGS {
        return Err(Halt::Refused(DdrawCase::OtherEarlyState.into()));
    }
    let device = state.table.any_device7_mut(this.0)?;
    let early = device.early.is_some();
    // 実機: Direct3D 6 の ADDRESS は両軸に効くが、両軸の読める値は変えない (d3d6text.golden)。
    for at in written(index.0).into_iter().flatten().filter(|at| !early || *at == index.0) {
        let changed = if let Some(entry) = device.texstates.iter_mut().find(|(level, state, _)| *level == stage.0 && *state == at) {
            std::mem::replace(&mut entry.2, value.0) != value.0
        } else {
            device.texstates.push((stage.0, at, value.0));
            texstate_default(Stage { stage: stage.0, state: at }) != value.0
        };
        if changed && stage.0 == 0 && let Some(early) = &mut device.early {
            for index in written(at).into_iter().flatten() {
                early.texels.put(Put { index, value: value.0 });
            }
        }
    }
    Ok(Answer::new(DD_OK))
}

#[cfg(kani)]
mod proofs;
