//! 定数のバッファと標本の取り方を、シェーダの段の口へ結び付ける方法。
//!
//! 実機 (guest/d3d11slots.golden): 口の見せる範囲は、範囲を渡さなければ 4096 個の全体。範囲は 16 の倍数で 4096 個までで、一つでも
//! 外れる組があれば呼び出しの全体を無視する。

use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Index};
use super::bind::{Slot, attach, pointers, spread, within};
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::resource::Shape;
use sake_d3d11_core::states::Class;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Id, put};

/// 範囲を渡さない呼び出し (版 1 の前の関数) の、始まりと長さの並び。
const NO_RANGES: (Va, Va) = (Va::new(0), Va::new(0));
/// 段ごとの定数のバッファの口の数 (D3D11_COMMONSHADER_CONSTANT_BUFFER_API_SLOT_COUNT)。
const BUFFERS: u32 = 14;
/// 段ごとの標本の取り方の口の数 (D3D11_COMMONSHADER_SAMPLER_SLOT_COUNT)。
const SAMPLERS: u32 = 16;
/// シェーダに見せられる定数の数の上限 (D3D11_REQ_CONSTANT_BUFFER_ELEMENT_COUNT)。
const WHOLE: u32 = 4096;
/// 定数のバッファにする旗 (D3D11_BIND_CONSTANT_BUFFER)。
const CONSTANT: u32 = 4;

/// 最初の定数 `first` から `count` 個を見せられるか。
///
/// # 契約
/// - 後: どちらも 16 の倍数で、数が 4096 以下なら真 @test(sake::guests d3d11slots::the_default_host_matches_windows) @kani(d3d11_constant_ranges)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
pub(super) const fn fits([first, count]: [u32; 2]) -> bool {
    first.is_multiple_of(16) && count.is_multiple_of(16) && count <= WHOLE
}

/// ポインタ `this` の、旗 `bind` を持つバッファ (NULL は空)。
pub(super) fn buffer(dxgi: &Dxgi, api: &'static str, this: u32, bind: u32) -> Result<Option<Id>, End> {
    if this == 0 {
        return Ok(None);
    }
    let (id, resource) = dxgi.resource(api, this)?;
    if resource.shape != Shape::Buffer {
        return Err(unsupported(api, D3d11Case::NotResource));
    }
    if resource.bind & bind == 0 { Err(unsupported(api, D3d11Case::BufferBind)) } else { Ok(Some(id)) }
}

/// 段 `stage` の定数のバッファを、見せる範囲 `ranges` (最初の定数の並びと数の並び) と共に結び付ける。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 口がそのバッファと範囲 (範囲が NULL なら全体)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va), (Va, Va)) -> Result<Reply, End>)]
fn set_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, list): (ComObject, Index, DataLength, Va), (firsts, counts): (Va, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, BUFFERS, (start.0, count.0))?;
    let whole = firsts.get() == 0 && counts.get() == 0;
    if !whole && (firsts.get() == 0 || counts.get() == 0) {
        return Err(unsupported(api, D3d11Case::HalfRange));
    }
    let list = pointers(ctx, api, list.get(), count.0)?;
    let given = if whole { 0 } else { count.0 };
    let firsts = pointers(ctx, api, firsts.get(), given)?;
    let counts = pointers(ctx, api, counts.get(), given)?;
    let ranges: Vec<[u32; 2]> = firsts.into_iter().zip(counts).map(|(first, count)| [first, count]).collect();
    if !ranges.iter().all(|range| fits(*range)) {
        return Ok(Reply::Return(0));
    }
    let mut ranges = ranges.into_iter();
    for (slot, this) in (start.0..BUFFERS).zip(list) {
        let new = buffer(ctx.dll(), api, this, CONSTANT)?;
        let known = &mut ctx.dll_mut().pipeline_mut(context)?.ranges;
        known.remove(&(stage, slot));
        if let Some(range) = ranges.next()
            && new.is_some()
        {
            known.insert((stage, slot), range);
        }
        attach(ctx, context, Slot::Constants(stage, slot), new)?;
    }
    Ok(Reply::Return(0))
}

/// 段 `stage` の定数のバッファを `out` へ、見せる範囲を `firsts` と `counts` へ書く。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 口のバッファ (参照を一つずつ増やす) か NULL と、NULL でない出力先には範囲 (結び付けた範囲が無ければ 0 と 4096) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va), (Va, Va)) -> Result<Reply, End>)]
fn get_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, out): (ComObject, Index, DataLength, Va), (firsts, counts): (Va, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, BUFFERS, (start.0, count.0))?;
    spread(ctx, api, context, (out.get(), count.0), |at| Slot::Constants(stage, start.0.saturating_add(at)))?;
    let known = &ctx.dll().pipeline(context)?.ranges;
    let mut lists = [Vec::new(), Vec::new()];
    for (slot, _) in (start.0..BUFFERS).zip(0..count.0) {
        let range = known.get(&(stage, slot)).copied().unwrap_or([0, WHOLE]);
        for (list, word) in lists.iter_mut().zip(range) {
            list.extend(word.to_le_bytes());
        }
    }
    for (out, list) in [firsts, counts].into_iter().zip(lists) {
        if out.get() != 0 {
            put(ctx, api, out.get(), &list)?;
        }
    }
    Ok(Reply::Return(0))
}

/// 段 `stage` の標本の取り方を結び付ける。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 口がその状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
fn set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, list): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, SAMPLERS, (start.0, count.0))?;
    for (slot, this) in (start.0..SAMPLERS).zip(pointers(ctx, api, list.get(), count.0)?) {
        let new = super::raster::chosen(ctx.dll(), api, this, Class::Sampler)?;
        attach(ctx, context, Slot::Sampler(stage, slot), new)?;
    }
    Ok(Reply::Return(0))
}

/// 段 `stage` の標本の取り方を書く。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 口の状態 (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
fn get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, start, count, out): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    within(api, SAMPLERS, (start.0, count.0))?;
    spread(ctx, api, context, (out.get(), count.0), |at| Slot::Sampler(stage, start.0.saturating_add(at)))?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::VSSetConstantBuffers", Stage::Vertex, args, NO_RANGES)
}

/// ID3D11DeviceContext1::VSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 頂点シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::VSSetConstantBuffers1", Stage::Vertex, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::VSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 頂点シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::VSSetSamplers", Stage::Vertex, args)
}

/// ID3D11DeviceContext::VSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::VSGetConstantBuffers", Stage::Vertex, args, NO_RANGES)
}

/// ID3D11DeviceContext1::VSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::VSGetConstantBuffers1", Stage::Vertex, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::VSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 頂点シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::VSGetSamplers", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::HSSetConstantBuffers", Stage::Hull, args, NO_RANGES)
}

/// ID3D11DeviceContext1::HSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 外殻シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn hs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::HSSetConstantBuffers1", Stage::Hull, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::HSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 外殻シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::HSSetSamplers", Stage::Hull, args)
}

/// ID3D11DeviceContext::HSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::HSGetConstantBuffers", Stage::Hull, args, NO_RANGES)
}

/// ID3D11DeviceContext1::HSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn hs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::HSGetConstantBuffers1", Stage::Hull, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::HSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 外殻シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn hs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::HSGetSamplers", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::DSSetConstantBuffers", Stage::Domain, args, NO_RANGES)
}

/// ID3D11DeviceContext1::DSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 領域シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ds_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::DSSetConstantBuffers1", Stage::Domain, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::DSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 領域シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::DSSetSamplers", Stage::Domain, args)
}

/// ID3D11DeviceContext::DSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::DSGetConstantBuffers", Stage::Domain, args, NO_RANGES)
}

/// ID3D11DeviceContext1::DSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ds_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::DSGetConstantBuffers1", Stage::Domain, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::DSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 領域シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ds_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::DSGetSamplers", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 形シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::GSSetConstantBuffers", Stage::Geometry, args, NO_RANGES)
}

/// ID3D11DeviceContext1::GSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 形シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::GSSetConstantBuffers1", Stage::Geometry, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::GSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 形シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::GSSetSamplers", Stage::Geometry, args)
}

/// ID3D11DeviceContext::GSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::GSGetConstantBuffers", Stage::Geometry, args, NO_RANGES)
}

/// ID3D11DeviceContext1::GSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::GSGetConstantBuffers1", Stage::Geometry, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::GSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 形シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::GSGetSamplers", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::PSSetConstantBuffers", Stage::Pixel, args, NO_RANGES)
}

/// ID3D11DeviceContext1::PSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 画素シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ps_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::PSSetConstantBuffers1", Stage::Pixel, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::PSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 画素シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::PSSetSamplers", Stage::Pixel, args)
}

/// ID3D11DeviceContext::PSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::PSGetConstantBuffers", Stage::Pixel, args, NO_RANGES)
}

/// ID3D11DeviceContext1::PSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::PSGetConstantBuffers1", Stage::Pixel, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::PSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 画素シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::PSGetSamplers", Stage::Pixel, args)
}

/// ID3D11DeviceContext::CSSetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がそのバッファの全体 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_set_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext::CSSetConstantBuffers", Stage::Compute, args, NO_RANGES)
}

/// ID3D11DeviceContext1::CSSetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈と定数のバッファでない、口の外、片方だけの範囲、読めない番地なら `End`
/// - 後: 計算シェーダの口がそのバッファと範囲 (NULL なら空)。見せられない範囲が一つでもあれば何も変えない @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cs_set_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    set_buffers(ctx, "ID3D11DeviceContext1::CSSetConstantBuffers1", Stage::Compute, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::CSSetSamplers。
///
/// # 契約
/// - 拒む: 文脈と標本の状態でない、口の外、読めない番地なら `End`
/// - 後: 計算シェーダの口がその標本の状態 (NULL なら空) @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_set_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    set_samplers(ctx, "ID3D11DeviceContext::CSSetSamplers", Stage::Compute, args)
}

/// ID3D11DeviceContext::CSGetConstantBuffers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口のバッファ (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_constant_buffers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext::CSGetConstantBuffers", Stage::Compute, args, NO_RANGES)
}

/// ID3D11DeviceContext1::CSGetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口のバッファ (参照を一つずつ増やす) か NULL と、見せる範囲を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_constant_buffers1(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, firsts, counts): (ComObject, Index, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    get_buffers(ctx, "ID3D11DeviceContext1::CSGetConstantBuffers1", Stage::Compute, (this, start, count, list), (firsts, counts))
}

/// ID3D11DeviceContext::CSGetSamplers。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先なら `End`
/// - 後: 計算シェーダの口の標本の状態 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_samplers(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    get_samplers(ctx, "ID3D11DeviceContext::CSGetSamplers", Stage::Compute, args)
}
