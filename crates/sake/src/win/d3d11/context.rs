//! 直ちの文脈 (ID3D11DeviceContext) の、文脈そのものを尋ねる方法。

use super::Kind as Child;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d11Case;
use crate::win::ctx::Ctx;
use crate::win::dxgi::Dxgi;
use crate::win::dxgi::object::{Face, Id, Kind, face, put};

impl Dxgi {
    /// 面 `this` の文脈の番号。
    ///
    /// # 契約
    /// - 拒む: 文脈の面でなければ `End`
    /// - 後: 文脈
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Id, End>)]
    pub(super) fn context(&self, api: &'static str, this: u32) -> Result<Id, End> {
        let id = self.id(api, this)?;
        let Kind::Child(Child::Context(_)) = self.object(id)?.kind else {
            return Err(unsupported(api, D3d11Case::NotContext));
        };
        Ok(id)
    }
}

/// ID3D11DeviceContext::GetType — 直ちの文脈。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: D3D11_DEVICE_CONTEXT_IMMEDIATE (0) @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext::GetType", this)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::GetContextFlags — 直ちの文脈の旗。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 0 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_context_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext::GetContextFlags", this)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceChild::GetDevice — 装置の子はどれも同じ。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: 装置の主な面を書き、参照を一つ増やす @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceChild::GetDevice";
    let id = ctx.dll().id(API, this)?;
    let device = ctx.dll().device_of(id)?;
    ctx.dll_mut().retain(device)?;
    let addr = face(ctx, device, Face::Main)?;
    put(ctx, API, out, &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// ID3DUserDefinedAnnotation::EndEvent — 印を読む道具が無い。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: -1 @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn annotation_end(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::EndEvent", this)?;
    Ok(Reply::Return(u32::MAX))
}

/// ID3DUserDefinedAnnotation::BeginEvent — 印を読む道具が無い。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 名前を読まずに -1 @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn annotation_begin(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name): (u32, u32)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::BeginEvent", this)?;
    Ok(Reply::Return(u32::MAX))
}

/// ID3DUserDefinedAnnotation::SetMarker — 印を読む道具が無い。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 名前を読まずに戻る @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn annotation_mark(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name): (u32, u32)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::SetMarker", this)?;
    Ok(Reply::Return(0))
}

/// 印を読む道具があるか (ID3DUserDefinedAnnotation::GetStatus と ID3D11DeviceContext2::IsAnnotationEnabled)。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 道具が無いので 0 @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn annotation_status(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::GetStatus", this)?;
    Ok(Reply::Return(0))
}

/// 文脈の、名前と数の印 (SetMarkerInt と BeginEventInt) — 印を読む道具が無い。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 名前を読まずに戻る @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn mark_with_number(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name, _number): (u32, u32, u32)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext2::SetMarkerInt", this)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext2::EndEvent — 印を読む道具が無い。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 何もせずに戻る @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn context_end_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext2::EndEvent", this)?;
    Ok(Reply::Return(0))
}
