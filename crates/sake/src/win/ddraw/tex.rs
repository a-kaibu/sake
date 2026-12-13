//! IDirect3DDevice7 のテクスチャ — SetTexture・GetTexture とテクスチャのステージの
//! ステート (SetTextureStageState・GetTextureStageState)。実機はどちらも検査しない
//! (d3d7tex.golden・d3d7tss.golden)。

use super::api::{E_INVALIDARG, DD_OK, drop_ref, retain, write_out};
use super::d3d::{device7, device7_mut};
use crate::end::End;
use crate::win::api::{At, unsupported};
use crate::win::{Env, Reply, Windows};

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 段のテクスチャのポインタを書く。据えていなければ 0 (d3d7tex.golden の gettex-default)
///   @test(sake::d3d7tex d3d7tex::the_d3d7tex_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書き込みの途中で止まりうる
pub(super) fn get_texture(win: &mut Windows, env: &mut Env<'_>, _: At, [this, stage, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTexture";
    let texture = device7(win, API, this)?.textures.iter().find(|(at, _)| *at == stage).map(|(_, h)| *h).unwrap_or(0);
    if texture != 0 && win.ddraw.objects.contains_key(&texture) {
        retain(win, API, texture)?;
    }
    if !write_out(win, env, API, out, &texture.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 段にテクスチャを据える — 実機は検査しないので NULL も面でないものも段 99 も
///   DD_OK (d3d7tex.golden)。NULL は段を空にする @test(sake::d3d7tex d3d7tex::the_d3d7tex_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる win — 参照の貸し借りの途中で止まりうる
pub(super) fn set_texture(win: &mut Windows, env: &mut Env<'_>, _: At, [this, stage, texture]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTexture";
    let _ = device7(win, API, this)?;
    let known = texture != 0 && win.ddraw.objects.contains_key(&texture);
    if known {
        retain(win, API, texture)?;
    }
    let dev = device7_mut(win, API, this)?;
    let old = dev.textures.iter().position(|(at, _)| *at == stage).map(|at| dev.textures.remove(at).1);
    if texture != 0 {
        device7_mut(win, API, this)?.textures.push((stage, texture));
    }
    if let Some(old) = old
        && win.ddraw.objects.contains_key(&old)
    {
        let _ = drop_ref(win, env, old)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、NULL の出力先、書けない出力先なら `End`
/// - 後: DD_OK で値は書いたもの、無ければ既定。実機は検査しない — 段 99 もステート 99 も
///   0 も DD_OK (d3d7tss.golden)
/// - 変える: env
/// - 失敗: 変えうる env — 書き出しの途中で止まる
pub(super) fn get_texture_stage_state(win: &mut Windows, env: &mut Env<'_>, _: At, [this, stage, index, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTextureStageState";
    if out == 0 {
        return Err(unsupported(API, "NULL の出力先"));
    }
    let dev = device7(win, API, this)?;
    let value = dev
        .texstates
        .iter()
        .find(|(at, st, _)| *at == stage && *st == index)
        .map(|(_, _, v)| *v)
        .unwrap_or_else(|| super::texstate_default(stage, index));
    if !write_out(win, env, API, out, &value.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: DD_OK で値は覚えた。実機は検査しない — 段 99 もステート 99 も DD_OK (d3d7tss.golden)
/// - 変える: win
/// - 失敗: 何も変えない
pub(super) fn set_texture_stage_state(win: &mut Windows, _env: &mut Env<'_>, _: At, [this, stage, index, value]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTextureStageState";
    let dev = device7_mut(win, API, this)?;
    // ADDRESS (12) はレガシーで両軸に効く (実機: d3d7tss.golden の uvlegacy-u13)
    let indices: &[u32] = if index == 12 { &[12, 13, 14] } else { &[index] };
    for ix in indices {
        if let Some(entry) = dev.texstates.iter_mut().find(|(at, st, _)| *at == stage && *st == *ix) {
            entry.2 = value;
        } else {
            dev.texstates.push((stage, *ix, value));
        }
    }
    Ok(Reply::Return(DD_OK))
}
