//! 計算の段を動かす (ID3D11DeviceContext::Dispatch)。命令を動かすのは [`sake_raster::shading::compute`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Index, Number};
use sake::win::ctx::Ctx;
use sake_d3d11_core::compute::{self, Bound, Stored};
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::draw::Span;
use sake_d3d11_core::pipeline::Slot;
use sake_raster::shading::compute::{Written, group};

use super::cases::D3d11Case;
use super::command::{Command, submit};
use super::draw::{code, part, program};
use super::store;
use crate::dxgi::Dxgi;

/// ID3D11DeviceContext::Dispatch。
///
/// # 契約
/// - 拒む: 文脈でない、65535 より多い組、測っていない結び付きなら `End`
/// - 後: 直ちの文脈なら組を動かし、遅延コンテキストなら記録する @test(sake::guests d3d11compute::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 動かす途中で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number, Number, Number)) -> Result<Reply, End>)]
pub(super) fn dispatch(ctx: &mut Ctx<'_, '_, Dxgi>, (this, across, down, deep): (ComObject, Number, Number, Number)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Dispatch";
    if ctx.dll().drops(API, this.0)? {
        return Ok(Reply::Return(0));
    }
    let context = ctx.dll().context(API, this.0)?;
    let groups = [across.0, down.0, deep.0];
    let pipeline = Box::new(ctx.dll().pipeline(context)?.clone());
    submit(ctx, API, context, Command::Dispatch { pipeline, groups })?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::DispatchIndirect。
///
/// # 契約
/// - 拒む: 文脈かバッファでなければ `End`
/// - 後: 直ちの文脈なら引数のバッファの中身の組を動かし、遅延コンテキストなら記録する @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn dispatch_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, (this, buffer, offset): (ComObject, ComObject, Index)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::DispatchIndirect";
    let context = ctx.dll().context(API, this.0)?;
    let (arguments, _) = ctx.dll().resource(API, buffer.0)?;
    if ctx.dll().detached(context)? {
        return Ok(Reply::Return(0));
    }
    let pipeline = Box::new(ctx.dll().pipeline(context)?.clone());
    submit(ctx, API, context, Command::DispatchIndirect { pipeline, arguments, offset: offset.0 })?;
    Ok(Reply::Return(0))
}

/// 引数のバッファ `arguments` の位置 `offset` の組の数を読んで動かす (実行する時の中身を読む)。
///
/// # 契約
/// - 拒む: 引数のバッファの旗が無いか、位置が 4 の倍数でないか、語がバッファに収まらなければ `End`
/// - 後: 読んだ組の数で動かした @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Id, u32) -> Result<(), End>)]
pub(super) fn run_indirect(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, arguments: Id, offset: u32) -> Result<(), End> {
    let refused = || unsupported(api, D3d11Case::DispatchArguments);
    let len = Stored { misc: ctx.dll().resource_of(arguments)?.misc, offset }.read_len().ok_or_else(refused)?;
    let bytes = part(ctx, arguments, Span { offset, len })?;
    let groups = compute::groups(&bytes).ok_or_else(refused)?;
    run(ctx, api, context, groups)
}

/// 文脈 `context` の計算の段を `groups` の組だけ動かす。
///
/// # 契約
/// - 拒む: 65535 より多い組か、測っていない結び付きなら `End`
/// - 後: 組を z・y・x の順に動かし、書き込みを結び付けたバッファに写す。計算のシェーダが無ければ何も変わらない @test(sake::guests d3d11compute::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 動かす途中で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, [u32; 3]) -> Result<(), End>)]
pub(super) fn run(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, groups: [u32; 3]) -> Result<(), End> {
    if !compute::dispatchable(groups) {
        return Err(unsupported(api, D3d11Case::DispatchSize));
    }
    let pipeline = ctx.dll().pipeline(context)?;
    if pipeline.at(Slot::Shader(Stage::Compute)).is_none() || groups.contains(&0) {
        return Ok(());
    }
    if pipeline.at(Slot::Condition).is_some() || !pipeline.counting.is_empty() {
        return Err(unsupported(api, D3d11Case::DrawStages));
    }
    let recipe = code(ctx.dll(), api, pipeline, Stage::Compute)?;
    let targets = bound(ctx.dll(), api, context, recipe.stores())?;
    let program = program(ctx, context, Stage::Compute, recipe)?;
    let [across, down, deep] = groups;
    for z in 0..deep {
        for y in 0..down {
            for x in 0..across {
                for write in group(&program, [x, y, z]) {
                    apply(ctx, &targets, write)?;
                }
            }
        }
    }
    Ok(())
}

/// 書く口 `slots` の、バッファと見せる要素の範囲。
///
/// # 契約
/// - 拒む: 型のある 32 ビットの整数のバッファでない見え方なら `End`
/// - 後: 結び付いた口の範囲。結び付いていない口は無い @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, Id, &[u32]) -> Result<Vec<(u32, Id, Bound)>, End>)]
fn bound(dxgi: &Dxgi, api: &'static str, context: Id, slots: &[u32]) -> Result<Vec<(u32, Id, Bound)>, End> {
    let pipeline = dxgi.pipeline(context)?;
    let mut found = Vec::new();
    for &slot in slots {
        let Some(id) = pipeline.at(Slot::ComputeView(slot)) else { continue };
        let view = dxgi.view_of(id).ok_or(sake::win::state("計算の段の見え方が無い"))?;
        let held = Bound::of(view, dxgi.resource_of(view.resource)?.shape).ok_or(unsupported(api, D3d11Case::ComputeView))?;
        found.push((slot, view.resource, held));
    }
    Ok(found)
}

/// 一つの書き込みを、口のバッファに写す。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 見せる範囲の要素なら値の下の語を書く。結び付いていない口と範囲の外は何も変わらない @test(sake::guests d3d11compute::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &[(u32, Id, Bound)], Written) -> Result<(), End>)]
fn apply(ctx: &mut Ctx<'_, '_, Dxgi>, targets: &[(u32, Id, Bound)], write: Written) -> Result<(), End> {
    for &(slot, resource, held) in targets {
        if sake_num::host_len(slot) != write.slot {
            continue;
        }
        if let Some(offset) = held.offset(write.element) {
            let [first, ..] = write.value;
            store::write(ctx, resource, offset, &first.to_le_bytes())?;
        }
    }
    Ok(())
}
