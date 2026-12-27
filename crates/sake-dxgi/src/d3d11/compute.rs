//! 計算の段を動かす (ID3D11DeviceContext::Dispatch)。命令を動かすのは [`sake_raster::shading::compute`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Index, Number};
use sake::win::ctx::Ctx;
use sake_d3d11_core::compute::{self, Destination, Expected, Stored};
use sake_d3d11_core::view::Role;
use sake_d3d11_core::resource::{MISC_STRUCTURED, Shape};
use sake_d3d11_core::dxbc::Stage;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::draw::Span;
use sake_d3d11_core::pipeline::Slot;
use sake_raster::shading::compute::{Bank, Window, group};
use sake_raster::shading::program::{Binding, Recipe};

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

/// ID3D11DeviceContext::CopyStructureCount。
///
/// # 契約
/// - 拒む: 文脈とバッファと順番の無い見え方でなければ `End`
/// - 後: 直ちの文脈なら数えを写し、遅延コンテキストなら記録する @test(sake::guests d3d11append::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn copy_structure_count(ctx: &mut Ctx<'_, '_, Dxgi>, (this, buffer, offset, source): (ComObject, ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CopyStructureCount";
    let context = ctx.dll().context(API, this.0)?;
    let (into, _) = ctx.dll().resource(API, buffer.0)?;
    let (view, _) = ctx.dll().view(API, source.0, Role::Unordered)?;
    if ctx.dll().detached(context)? {
        return Ok(Reply::Return(0));
    }
    submit(ctx, API, context, Command::CopyCount { into, offset: offset.0, view })?;
    Ok(Reply::Return(0))
}

/// 見え方 `view` の数えを、バッファ `into` の位置 `offset` に写す。
///
/// # 契約
/// - 拒む: 行き先がバッファでなければ `End`
/// - 後: 数えの旗の無い見え方と、写せない行き先なら何も変わらない @test(sake::guests d3d11append::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Id, u32) -> Result<(), End>)]
pub(super) fn copy_count(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, into: Id, view: Id, offset: u32) -> Result<(), End> {
    let dxgi = ctx.dll();
    let source = dxgi.view_of(view).ok_or(sake::win::state("数えを写す見え方が無い"))?;
    let (counted, count) = (source.counted(), source.count);
    let resource = dxgi.resource_of(into)?;
    if resource.shape != Shape::Buffer {
        return Err(unsupported(api, D3d11Case::CountDestination));
    }
    let size = resource.desc.first().copied().ok_or(sake::win::state("バッファの大きさが無い"))?;
    if counted && (Destination { misc: resource.misc, size }).takes(offset) {
        store::write(ctx, into, offset, &count.to_le_bytes())?;
    }
    Ok(())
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
    let (mut bank, targets) = bound(ctx, api, context, &recipe)?;
    let program = program(ctx, context, Stage::Compute, recipe)?;
    let [across, down, deep] = groups;
    for z in 0..deep {
        for y in 0..down {
            for x in 0..across {
                group(&program, [x, y, z], &mut bank);
            }
        }
    }
    for window in bank.written {
        for target in targets.iter().filter(|target| target.slot == window.slot) {
            store::write(ctx, target.resource, target.span.offset, &window.bytes)?;
            ctx.dll_mut().view_mut(target.view)?.count = window.count;
        }
    }
    Ok(())
}

/// 書き戻す先のバッファの範囲。
#[derive(Clone, Copy, Debug)]
struct Target {
    /// 順番の無い見え方の口。
    slot: u32,
    /// 数えを持つ見え方。
    view: Id,
    /// 資源。
    resource: Id,
    /// 見せる範囲。
    span: Span,
}

/// シェーダー `recipe` の宣言の口に結び付けたバッファの中身と、書き戻す先。
///
/// # 契約
/// - 拒む: 宣言の並べ方と違う見え方か、数えを使うのに数えの旗の無い見え方なら `End`
/// - 後: 結び付いた口の見せる範囲。結び付いていない口は無い @test(sake::guests d3d11compute::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ゲストのメモリを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, &Recipe) -> Result<(Bank, Vec<Target>), End>)]
fn bound(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, recipe: &Recipe) -> Result<(Bank, Vec<Target>), End> {
    let mut bank = Bank::default();
    let mut targets = Vec::new();
    let counting = recipe.counting();
    for Binding { written, slot, layout } in recipe.bindings() {
        let at = if written { Slot::ComputeView(slot) } else { Slot::Resource(Stage::Compute, slot) };
        let dxgi = ctx.dll();
        let Some(id) = dxgi.pipeline(context)?.at(at) else { continue };
        let view = dxgi.view_of(id).ok_or(sake::win::state("計算の段の見え方が無い"))?;
        let resource = dxgi.resource_of(view.resource)?;
        let structure = if resource.misc & MISC_STRUCTURED == 0 { None } else { resource.desc.last().copied() };
        let span = compute::window(view, resource.shape, Expected { layout, structure }).ok_or(unsupported(api, D3d11Case::ComputeView))?;
        if written && counting.contains(&slot) && !view.counted() {
            return Err(unsupported(api, D3d11Case::ComputeView));
        }
        let (resource, count) = (view.resource, view.count);
        let window = Window { slot, bytes: part(ctx, resource, span)?, count };
        if written {
            targets.push(Target { slot, view: id, resource, span });
            bank.written.push(window);
        } else {
            bank.read.push(window);
        }
    }
    Ok((bank, targets))
}
