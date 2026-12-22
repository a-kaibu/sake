//! IDirect3DDevice7 のテクスチャ — SetTexture・GetTexture とテクスチャのステージの
//! ステート (SetTextureStageState・GetTextureStageState)。実機はどちらも検査しない
//! (d3d7tex.golden・d3d7tss.golden)。

use crate::win::cases::DdrawCase;
use super::api::{DD_OK, write_out};
use super::refs::{core_of, drop_ref, lend, retain};
use super::d3d::{any_device7, any_device7_mut, device7, measured7};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::Reply;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 段のテクスチャのポインタを書く。据えていなければ 0 (d3d7tex.golden の gettex-default)
///   @test(sake::guests d3d7tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTexture";
    let texture = device7(ctx.dll(), API, this)?.textures.iter().find(|(at, _)| *at == stage).map_or(0, |(_, h)| *h);
    if texture == 0 {
        write_out(ctx, API, out, &0u32.to_le_bytes())?;
    } else {
        lend(ctx, API, out, texture)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 段にテクスチャを据える — 実機は検査しないので NULL も面でないものも段 99 も
///   DD_OK (d3d7tex.golden)。NULL は段を空にする。面なら、どの版で渡しても、作った版の番地を据えてその参照を増やす @test(sake::guests ddshare::the_default_host_matches_windows) @test(sake::guests d3d7tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照の貸し借りの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, texture): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTexture";
    let _ = any_device7(ctx.dll(), API, this)?;
    let texture = core_of(ctx.dll(), texture);
    let known = texture != 0 && ctx.dll().objects.contains_key(&texture);
    if known {
        retain(ctx, API, texture)?;
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this)?;
    let old = dev.textures.iter().position(|(at, _)| *at == stage).map(|at| dev.textures.remove(at).1);
    if texture != 0 {
        any_device7_mut(ctx.dll_mut(), API, this)?.textures.push((stage, texture));
    }
    if let Some(old) = old
        && ctx.dll().objects.contains_key(&old)
    {
        let _ = drop_ref(ctx, old)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、NULL の出力先、書けない出力先なら `End`
/// - 後: DD_OK で値は書いたもの、無ければ既定。実機は検査しない — 段 99 もステート 99 も
///   0 も DD_OK (d3d7tss.golden)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き出しの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_texture_stage_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, index, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTextureStageState";
    if out == 0 {
        return Err(unsupported(API, DdrawCase::NullOut));
    }
    let dev = measured7(ctx.dll(), API, this)?;
    let value = dev
        .texstates
        .iter()
        .find(|(at, st, _)| *at == stage && *st == index).map_or_else(|| super::texstate_default(stage, index), |(_, _, v)| *v);
    write_out(ctx, API, out, &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// ステート `index` への書き込みで変わるステート。
///
/// # 契約
/// - 後: ADDRESS (12) は自らと両軸 (13・14)、他は自らだけ (実機: d3d7tss.golden の uvlegacy-u13) @kani(ddraw_stage_writes)
///
/// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
#[flux_rs::spec(fn(u32) -> [Option<u32>; 3])]
pub(super) const fn written(index: u32) -> [Option<u32>; 3] {
    if index == 12 { [Some(12), Some(13), Some(14)] } else { [Some(index), None, None] }
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: DD_OK で値は覚えた。実機は検査しない — 段 99 もステート 99 も DD_OK (d3d7tss.golden)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_texture_stage_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, index, value): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTextureStageState";
    measured7(ctx.dll(), API, this)?;
    let dev = any_device7_mut(ctx.dll_mut(), API, this)?;
    for ix in written(index).into_iter().flatten() {
        if let Some(entry) = dev.texstates.iter_mut().find(|(at, st, _)| *at == stage && *st == ix) {
            entry.2 = value;
        } else {
            dev.texstates.push((stage, ix, value));
        }
    }
    Ok(Reply::Return(DD_OK))
}
