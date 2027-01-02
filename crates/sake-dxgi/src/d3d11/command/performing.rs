//! 記録した命令を行う。
use super::*;

/// 直ちの文脈 `context` で命令を行う。
///
/// # 契約
/// - 拒む: 指す物が無いか、命令を行えなければ `End`
/// - 後: 命令の分だけ中身か問い合わせが進む。描画は記録した時の状態で描き、文脈の状態は変えない @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(super) fn perform(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, command: Command) -> Result<(), End> {
    if !crate::d3d11::keyed::admit(ctx.dll(), api, &command)? {
        return Ok(());
    }
    match command {
        Command::Fill { resource, sheets, apart, pixel, mask } => fill(ctx.dll_mut(), resource, &sheets, apart, (pixel, mask)),
        Command::Write { to, sub, region, bytes } => {
            let part = ctx.dll().resource_of(to)?.part(sub).ok_or(state("資源の番が無い"))?;
            scatter(ctx, to, part, region.into(), &bytes)
        }
        Command::Copy { to, to_sub, place, from, from_sub, region } => {
            let into = ctx.dll().resource_of(to)?.part(to_sub);
            let part = ctx.dll().resource_of(from)?.part(from_sub);
            let (into, part) = into.zip(part).ok_or(state("資源の番が無い"))?;
            let bytes = extract(ctx, from, part, region.into())?;
            scatter(ctx, to, into, place.into(), &bytes)
        }
        Command::Resolve { to, to_sub, from, from_sub, format } => crate::d3d11::resolve::resolve(ctx, (to, to_sub), (from, from_sub), format),
        Command::Mips { resource, format, volume, steps } => steps.into_iter().try_for_each(|step| crate::d3d11::shrink::shrink(ctx, resource, format, step, volume)),
        Command::Draw { pipeline, count, order, instances } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            crate::d3d11::draw::render(ctx, api, context, Call { count, order, instances })?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Indirect { pipeline, arguments, offset, listed } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            crate::d3d11::draw::render_indirect(ctx, api, context, arguments, (offset, listed))?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Dispatch { pipeline, groups } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            crate::d3d11::compute::run(ctx, api, context, groups)?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::DispatchIndirect { pipeline, arguments, offset } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            crate::d3d11::compute::run_indirect(ctx, api, context, arguments, offset)?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Count { view, value } => {
            ctx.dll_mut().view_mut(view)?.count = value;
            Ok(())
        }
        Command::CopyCount { into, offset, view } => crate::d3d11::compute::copy_count(ctx, api, into, view, offset),
        Command::Begin(query) => crate::d3d11::query::advance(ctx, context, query, Progress::Open),
        Command::End(query) => {
            let now = performance_count(ctx.now());
            crate::d3d11::query::advance(ctx, context, query, Progress::Ended(now))
        }
    }
}

/// 面 `sheets` を一画素 `pixel` で、覆い `mask` のビットだけ塗りつぶす命令を、資源 `id` の中身へ溜める。`apart` は、面が重ならないか。
///
/// # 契約
/// - 拒む: 面が 16 ビットの高さに収まらないか、中身がゲストのメモリにあれば内部の不変条件の違反
/// - 後: 読むと、面の全ての画素が塗られている @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる dxgi — 資源を借りた後で、中身がゲストのメモリに在ると分かって止まる
#[flux_rs::spec(fn(&mut Dxgi, Id, &[Sheet], bool, (Vec<u8>, Vec<u8>)) -> Result<(), End>)]
pub(super) fn fill(dxgi: &mut Dxgi, id: Id, sheets: &[Sheet], apart: bool, (pixel, mask): (Vec<u8>, Vec<u8>)) -> Result<(), End> {
    let odd = || state("塗りつぶす面");
    let bytes = u32::try_from(pixel.len()).map_err(|_| odd())?;
    let (surfaces, painted) = surfaces(sheets, bytes).ok_or_else(odd)?;
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(odd()) };
    let covers = apart && painted == sake::guest::len64(old.size()) && mask.iter().all(|bits| *bits == 0xFF);
    let painted = Contents::painted(smallvec::smallvec![core::mem::take(old)], &[covers], Action::Fill(0, Rc::new(Fill { surfaces, pixel, mask })));
    *old = painted.into_iter().next().ok_or_else(odd)?;
    Ok(())
}
