//! Begin と End の命令が問い合わせの進み方を変える。

use super::Kind as Child;
use sake_d3d11_core::query::Progress;
use sake::end::End;
use sake::win::state;
use sake::win::ctx::Ctx;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use crate::dxgi::Dxgi;

/// 問い合わせ `id` の進み方を、直ちの文脈 `context` で変える。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Id, Progress) -> Result<(), End>)]
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, id: Id, progress: Progress) -> Result<(), End> {
    let Kind::Child(Child::Query(found)) = &ctx.dll().object(id)?.kind else {
        return Err(state("問い合わせでないオブジェクト"));
    };
    if found.counts() {
        let counting = &mut ctx.dll_mut().pipeline_mut(context)?.counting;
        if progress == Progress::Open { counting.insert(id) } else { counting.remove(&id) };
    }
    if let Kind::Child(Child::Query(query)) = &mut ctx.dll_mut().object_mut(id)?.kind {
        query.advance(progress);
    }
    Ok(())
}
