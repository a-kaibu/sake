//! 問い合わせ (ID3D11Query・ID3D11Predicate) と、文脈の Begin・End・GetData。
//!
//! 命令はすぐに終わるので、End の後の答えはいつも出来ている。

use super::command::{Command, submit};
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, DataLength, Flags};
use super::Kind as Child;
use sake_d3d11_core::pipeline::Slot;
use super::bind::{attach, hand};
use sake_d3d11_core::query::{Data, Progress, Query, Ask};
use sake::end::End;
use sake::win::state;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, put};
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL};
use sake_kernel32::clock::PERFORMANCE_FREQUENCY;
use sake::win::ole32::com::S_OK;
mod ten;
pub(super) use ten::*;

impl Dxgi {
    /// 面 `this` の問い合わせの番号と状態。
    fn query(&self, api: &'static str, this: u32) -> Result<(Id, &Query), End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Query(query)) = &self.object(id)?.kind else {
            return Err(unsupported(api, D3d11Case::NotQuery));
        };
        Ok((id, query))
    }
}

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

/// ID3D11DeviceContext::Begin。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでなければ `End`
/// - 後: End まで答えが無くなる @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::Begin";
    let context = ctx.dll().context(API, this.0)?;
    let (id, _) = ctx.dll().query(API, query.0)?;
    submit(ctx, API, context, Command::Begin(id))?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::End。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでなければ `End`
/// - 後: 答えが出来る。時刻の答えは今の時計 @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::End";
    let context = ctx.dll().context(API, this.0)?;
    let (id, _) = ctx.dll().query(API, query.0)?;
    submit(ctx, API, context, Command::End(id))?;
    Ok(Reply::Return(0))
}

/// 問い合わせ `query` の答えを `out` へ書く。
///
/// # 契約
/// - 拒む: 問い合わせでないか、書けない出力先なら `End`
/// - 後: 大きさがあって出力先が NULL か、合わない旗か大きさは E_INVALIDARG、End の前は DXGI_ERROR_INVALID_CALL、他は大きさが 0 でなければ答えを書いて S_OK @test(sake::guests d3d10objects::the_default_host_matches_windows) @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, (Va, u32, u32), bool) -> Result<Reply, End>)]
fn answered(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, query: u32, (out, len, flags): (Va, u32, u32), legacy: bool) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query(api, query)?;
    if out.get() == 0 && len != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = match query.data(Ask { flags, len }, PERFORMANCE_FREQUENCY, legacy) {
        Data::Bad => return Ok(Reply::Return(E_INVALIDARG)),
        Data::Unready => return Ok(Reply::Return(INVALID_CALL)),
        Data::Ready(bytes) => bytes,
    };
    if len != 0 {
        put(ctx, api, out.get(), &bytes)?;
    }
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::GetData。
///
/// # 契約
/// - 拒む: 文脈と問い合わせでないか、書けない出力先なら `End`
/// - 後: [`answered`] の D3D11 の大きさの答え @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(super) fn get_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, query, out, len, flags): (ComObject, ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetData";
    let context = ctx.dll().context(API, this.0)?;
    if ctx.dll().deferred(context)? {
        return Ok(Reply::Return(INVALID_CALL));
    }
    answered(ctx, API, query.0, (out, len.0, flags.0), false)
}
