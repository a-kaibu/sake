//! IDirect3DDevice7 のテクスチャ — SetTexture・GetTexture とテクスチャのステージの
//! ステート (SetTextureStageState・GetTextureStageState)。実機はどちらも検査しない
//! (d3d7tex.golden・d3d7tss.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake_ddraw_core::legacy::stage_default_sixth;
use sake_ddraw_core::texels::texstate_default;
use sake::win::args::{ComObject, Index, Number, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::api::{DD_OK, write_out};
use super::refs::{core_of, drop_ref, lend, retain};
use super::d3d::{any_device7, any_device7_mut, device7, measured7};
use super::d3d::early::any_early;
use super::api::surface;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::Reply;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 段のテクスチャのポインタを書く。据えていなければ 0 (d3d7tex.golden の gettex-default)
///   @test(sake::guests d3d7tex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTexture";
    let texture = device7(ctx.dll(), API, this.0)?.textures.iter().find(|(at, _)| *at == stage.0).map(|(_, h)| *h).absent(Absent::Unset, 0);
    if texture == 0 {
        write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
    } else {
        lend(ctx, API, out.get(), texture)?;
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
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_texture(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, texture): (ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTexture";
    let _ = any_device7(ctx.dll(), API, this.0)?;
    let texture = core_of(ctx.dll(), texture.0);
    let known = texture != 0 && ctx.dll().objects.contains_key(&texture);
    if known {
        retain(ctx, API, texture)?;
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let old = dev.textures.iter().position(|(at, _)| *at == stage.0).map(|at| dev.textures.remove(at).1);
    if texture != 0 {
        any_device7_mut(ctx.dll_mut(), API, this.0)?.textures.push((stage.0, texture));
    }
    if let Some(old) = old
        && ctx.dll().objects.contains_key(&old)
    {
        let _ = drop_ref(ctx, old)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// Direct3D 6 の装置が受け付けない最初の段の状態 (TEXTURETRANSFORMFLAGS)。
const TRANSFORM_FLAGS: u32 = 24;

/// DD_OK で値は書いたもの、無ければ既定。実機は検査しない — 段 99 もステート 99 も。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, ValueType, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture_stage_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, index, out): (ComObject, Index, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTextureStageState";
    if out.get() == 0 {
        return Err(unsupported(API, DdrawCase::NullOut));
    }
    let dev = measured7(ctx.dll(), API, this.0)?;
    let value = dev
        .texstates
        .iter()
        .find(|(at, st, _)| *at == stage.0 && *st == index.0)
        .map(|(_, _, v)| *v)
        .absent_with(Absent::Unset, || dev.early.as_ref().and_then(|_| stage_default_sixth(index.0)).absent_with(Absent::Declined, || texstate_default(stage.0, index.0)));
    write_out(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// ステート `index` への書き込みで変わるステート。
///
/// # 契約
/// - 後: ADDRESS (12) は自らと両軸 (13・14)、他は自らだけ (実機: d3d7tss.golden の uvlegacy-u13) @kani(ddraw_stage_writes)
///
/// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
pub(super) const fn written(index: u32) -> [Option<u32>; 3] {
    if index == 12 { [Some(12), Some(13), Some(14)] } else { [Some(index), None, None] }
}

/// DD_OK で値は覚えた。実機は検査しない — 段 99 もステート 99 も DD_OK (d3d7tss.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Index, ValueType, Number)) -> Result<Reply, End>)]
pub(super) fn set_texture_stage_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, stage, index, value): (ComObject, Index, ValueType, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTextureStageState";
    if measured7(ctx.dll(), API, this.0)?.early.is_some() && index.0 >= TRANSFORM_FLAGS {
        return Err(unsupported(API, DdrawCase::OtherEarlyState));
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let early = dev.early.is_some();
    // 実機: Direct3D 6 の ADDRESS は両軸に効くが、両軸の読める値は変えない (d3d6text.golden)。
    for ix in written(index.0).into_iter().flatten().filter(|ix| !early || *ix == index.0) {
        let changed = if let Some(entry) = dev.texstates.iter_mut().find(|(at, st, _)| *at == stage.0 && *st == ix) {
            std::mem::replace(&mut entry.2, value.0) != value.0
        } else {
            dev.texstates.push((stage.0, ix, value.0));
            texstate_default(stage.0, ix) != value.0
        };
        if changed && stage.0 == 0 && let Some(early) = &mut dev.early {
            for ix in written(ix).into_iter().flatten() {
                early.texels.put(ix, value.0);
            }
        }
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DTexture2::GetHandle。面を指す 0 でない番号を書く。参照は増えない (d3d6text.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_texture_handle(ctx: &mut Ctx<'_, '_, Ddraw>, (this, device, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DTexture2::GetHandle";
    let core = core_of(ctx.dll(), this.0);
    surface(ctx.dll(), API, core)?;
    any_early(ctx.dll(), API, core_of(ctx.dll(), device.0))?;
    write_out(ctx, API, out.get(), &core.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
