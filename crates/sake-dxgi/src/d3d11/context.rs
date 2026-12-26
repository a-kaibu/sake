//! 直ちの文脈 (ID3D11DeviceContext) の、文脈そのものを尋ねる方法。

use sake::guest::Va;
use sake::win::args::{ComObject, Number};
use super::Kind as Child;
use sake::end::End;
use sake::win::state;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Kind, face, put};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;

impl Dxgi {
    /// 面 `this` (文脈か ID3D10Device) の文脈の番号。
    pub(super) fn context(&self, api: &'static str, this: u32) -> Result<Id, End> {
        let id = self.id(api, this)?;
        let object = self.object(id)?;
        if matches!(object.kind, Kind::Child(Child::Context(_) | Child::Deferred(_))) {
            return Ok(id);
        }
        // ID3D10Device の描画の段の方法は、装置の直ちの文脈に効く。
        if let Kind::Device(device) = &object.kind && object.shown(Face::Device10) == Some(this) {
            return if device.is_ten() { self.kept(id) } else { self.hidden(id) };
        }
        Err(unsupported(api, D3d11Case::NotContext))
    }

    /// 装置 `device` が D3D10 の面に答えるか。D3D10 の装置か、状態の物を作った装置。
    pub(crate) fn answers_ten(&self, device: Id) -> Result<bool, End> {
        Ok(self.object(device)?.held().len() > 1)
    }

    /// 装置 `device` の二つ目の文脈。
    ///
    /// D3D10 の装置では ID3D11DeviceContext として渡す方、状態の物を作った D3D11 の装置では D3D10 の面の呼び出しの方。
    fn hidden(&self, device: Id) -> Result<Id, End> {
        self.object(device)?.held().get(1).copied().ok_or(state("装置の二つ目の文脈が無い"))
    }

    /// 文脈 `id` の呼び出しが効かないか。効かない呼び出しは状態が残らず、描く・写す・消す命令は行わない。
    ///
    /// D3D10 の装置の ID3D11DeviceContext は効かない (guest/d3d10ghost.golden・d3d10pipe.golden)。D3D11 の装置は、D3D10 の形の
    /// 状態が入っている間は D3D11 の文脈が、他の間は D3D10 の面が効かない (guest/d3d11ctxten.golden)。
    pub(super) fn detached(&self, id: Id) -> Result<bool, End> {
        let device = self.device_of(id)?;
        let Kind::Device(found) = &self.object(device)?.kind else {
            return Err(state("装置の番号の相手が装置でない"));
        };
        if self.deferred(id)? {
            return Ok(false);
        }
        let primary = self.kept(device)?;
        if found.is_ten() {
            return Ok(primary != id);
        }
        if !self.answers_ten(device)? {
            return Ok(false);
        }
        Ok(self.ten_current(primary)? == (primary == id))
    }

    /// 面 `this` の文脈が、内容を変える命令を捨てるか。
    pub(super) fn drops(&self, api: &'static str, this: u32) -> Result<bool, End> {
        self.detached(self.context(api, this)?)
    }

    /// 装置 `device` の GetImmediateContext が返す文脈。
    pub(super) fn immediate(&self, device: Id) -> Result<Id, End> {
        match self.object(device)?.held().get(1) {
            Some(second) if matches!(&self.object(device)?.kind, Kind::Device(found) if found.is_ten()) => Ok(*second),
            Some(_) | None => self.kept(device),
        }
    }
}

/// ID3D11DeviceContext::GetType。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 直ちの文脈は D3D11_DEVICE_CONTEXT_IMMEDIATE (0)、遅延コンテキストは D3D11_DEVICE_CONTEXT_DEFERRED (1) @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let context = ctx.dll().context("ID3D11DeviceContext::GetType", this.0)?;
    Ok(Reply::Return(if ctx.dll().deferred(context)? { super::command::DEFERRED } else { 0 }))
}

/// ID3D11DeviceContext::GetContextFlags。
///
/// # 契約
/// - 拒む: 文脈でなければ `End`
/// - 後: 0 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_context_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext::GetContextFlags", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceChild::GetDevice";
    let id = ctx.dll().id(API, this.0)?;
    let device = ctx.dll().device_of(id)?;
    ctx.dll_mut().retain(device)?;
    let addr = face(ctx, device, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn annotation_end(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::EndEvent", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn annotation_begin(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name): (ComObject, Va)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::BeginEvent", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn annotation_mark(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name): (ComObject, Va)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::SetMarker", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn annotation_status(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().id("ID3DUserDefinedAnnotation::GetStatus", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Number)) -> Result<Reply, End>)]
pub(super) fn mark_with_number(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _name, _number): (ComObject, Va, Number)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext2::SetMarkerInt", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn context_end_event(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().context("ID3D11DeviceContext2::EndEvent", this.0)?;
    Ok(Reply::Return(0))
}
