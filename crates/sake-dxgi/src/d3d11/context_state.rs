//! ID3D11Device1::CreateDeviceContextState と ID3D11DeviceContext1::SwapDeviceContextState。
//!
//! 文脈は今の状態を自分の欄に持ち、状態の物は文脈に入れていない間の状態を持つ。入れ替えはこの二つを取り替える。

use sake_d3d11_core::context_state::{Asked, Emulated, Stored, listed_bytes};
use sake_d3d11_core::faces::{Face, Iid};
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::pipeline::Pipeline;
use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use super::Kind as Child;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::object::{Kind, face, let_go, make, place, put, read_iid};
use crate::dxgi::{Dxgi, E_INVALIDARG, S_FALSE};

impl Dxgi {
    /// 直ちの文脈 `primary` に D3D10 の形の状態が入っているか。
    pub(super) fn ten_current(&self, primary: Id) -> Result<bool, End> {
        let Some(current) = self.pipeline(primary)?.state else {
            return Ok(false);
        };
        let Kind::Child(Child::ContextState(stored)) = &self.object(current)?.kind else {
            return Err(state("文脈の状態の番号の相手が状態の物でない"));
        };
        Ok(stored.ten)
    }

    /// 文脈 `id` の状態を、呼び出しが効くかによらず書き換える。
    fn resident(&mut self, id: Id) -> Result<&mut Pipeline<Id>, End> {
        let Kind::Child(Child::Context(pipeline)) = &mut self.object_mut(id)?.kind else {
            return Err(state("直ちの文脈でないオブジェクト"));
        };
        Ok(pipeline)
    }

    /// 状態の物 `id` の中身。
    fn stored(&mut self, api: &'static str, id: Id) -> Result<&mut Stored<Id>, End> {
        let Kind::Child(Child::ContextState(stored)) = &mut self.object_mut(id)?.kind else {
            return Err(unsupported(api, D3d11Case::ContextState));
        };
        Ok(stored)
    }

    /// 装置 `device` の今の機能の段。状態を入れ替えていれば、入れた状態の段。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ `End`
    /// - 後: 直ちの文脈に入れた状態の段、入れていなければ作ったときの段 @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn level_now(&self, api: &'static str, this: u32) -> Result<u32, End> {
        let (device, found) = self.device(api, this)?;
        let Some(current) = self.pipeline(self.immediate(device)?)?.state else {
            return Ok(found.level());
        };
        let Kind::Child(Child::ContextState(stored)) = &self.object(current)?.kind else {
            return Err(state("文脈の状態の番号の相手が状態の物でない"));
        };
        Ok(stored.level)
    }
}

/// ID3D11Device1::CreateDeviceContextState の引数。
type Create = (ComObject, Flags, Va, Number, Number, Va, Va, Va);

/// ID3D11Device1::CreateDeviceContextState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 選んだ段を `chosen` へ書く (作れなければ 0)。作れない引数は E_INVALIDARG、出力先が NULL なら S_FALSE、他は参照 1 の状態の物を書いて S_OK @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Create) -> Result<Reply, End>)]
pub(super) fn create_context_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, flags, levels, many, sdk, iid, chosen, out): Create) -> Result<Reply, End> {
    const API: &str = "ID3D11Device1::CreateDeviceContextState";
    let (device, found) = ctx.dll().device(API, this.0)?;
    let single = !found.multithread();
    let emulated = match read_iid(ctx, API, iid.get())? {
        Some(Iid::Device | Iid::Device1) => Some(Emulated::Eleven),
        Some(Iid::Device10 | Iid::Device10_1) => Some(Emulated::Ten),
        _ => None,
    };
    let bytes = abi::read_vec(ctx.process(), ctx.env(), levels, sake::guest::host_len(listed_bytes(many.0))).or_unsupported(API, D3d11Case::BadPointer)?;
    let listed: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let level = emulated.and_then(|emulated| Asked { flags: flags.0, sdk: sdk.0, levels: &listed, emulated }.chosen(single).map(|level| (level, emulated)));
    if chosen.get() != 0 {
        put(ctx, API, chosen.get(), &level.map(|(level, _)| level).absent(Absent::Windows("d3d11ctxstate"), 0).to_le_bytes())?;
    }
    let Some((level, emulated)) = level else {
        if out.get() != 0 {
            put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        }
        return Ok(Reply::Return(E_INVALIDARG));
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    if !ctx.dll().answers_ten(device)? {
        let second = place(ctx.dll_mut(), Kind::Child(Child::Context(Box::default())), vec![device], Vec::new())?;
        ctx.dll_mut().keep(device, second)?;
    }
    let stored = Stored { level, pipeline: Pipeline::default(), ten: emulated == Emulated::Ten };
    let made = make(ctx, Kind::Child(Child::ContextState(Box::new(stored))), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext1::SwapDeviceContextState。
///
/// # 契約
/// - 拒む: 文脈でないか、この装置の状態の物でないか、D3D10 の装置の文脈 ([`D3d11Case::ContextStateOfTen`]) か、書けない出力先なら `End`
/// - 後: 文脈の状態は `next` の状態になり、`previous` は前の状態の物で参照が一つ増える。NULL の `next` と遅延コンテキストは何も変えず、`previous` に NULL を書く @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ替えの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn swap_context_state(ctx: &mut Ctx<'_, '_, Dxgi>, (this, next, previous): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext1::SwapDeviceContextState";
    let context = ctx.dll().context(API, this.0)?;
    let device = ctx.dll().device_of(context)?;
    if ctx.dll_mut().device_at_mut(device)?.is_ten() {
        return Err(unsupported(API, D3d11Case::ContextStateOfTen));
    }
    if next.0 == 0 || ctx.dll().deferred(context)? {
        if previous.get() != 0 {
            put(ctx, API, previous.get(), &0u32.to_le_bytes())?;
        }
        return Ok(Reply::Return(0));
    }
    let next = ctx.dll().id(API, next.0)?;
    if ctx.dll().device_of(next)? != device {
        return Err(unsupported(API, D3d11Case::ContextState));
    }
    ctx.dll_mut().stored(API, next)?;
    // 今の状態の番号は直ちの文脈が持つ。
    let current = ctx.dll().pipeline(context)?.state;
    let old = if let Some(old) = current {
        old
    } else {
        let level = ctx.dll_mut().device_at_mut(device)?.level();
        let stored = Stored { level, pipeline: Pipeline::default(), ten: false };
        let old = place(ctx.dll_mut(), Kind::Child(Child::ContextState(Box::new(stored))), vec![device], Vec::new())?;
        ctx.dll_mut().hold(old)?;
        old
    };
    if previous.get() != 0 {
        ctx.dll_mut().retain(old)?;
        let addr = face(ctx, old, Face::Main)?;
        put(ctx, API, previous.get(), &addr.to_le_bytes())?;
    }
    if old != next {
        ctx.dll_mut().hold(next)?;
        move_state(ctx.dll_mut(), API, (device, context), (old, next))?;
        let_go(ctx, old)?;
    } else if current.is_none() {
        return Err(state("作ったばかりの状態が次の状態と同じ"));
    }
    Ok(Reply::Return(0))
}

/// 文脈の状態を物 `old` へ返し、物 `next` の状態を入れる。状態は、その形の面の呼び出しが効く文脈が持つ。
///
/// # 契約
/// - 拒む: 状態の物か文脈でなければ `End`
/// - 後: `primary` の状態の番号は `next`。`next` の状態は、D3D10 の形なら二つ目の文脈、他は直ちの文脈にある @test(sake::guests d3d11ctxten::the_default_host_matches_windows)
/// - 変える: dxgi
/// - 失敗: 変えうる dxgi — 移す途中で止まる
fn move_state(dxgi: &mut Dxgi, api: &'static str, (device, primary): (Id, Id), (old, next): (Id, Id)) -> Result<(), End> {
    let second = dxgi.object(device)?.held().get(1).copied().ok_or(state("装置の二つ目の文脈が無い"))?;
    let from = if dxgi.stored(api, old)?.ten { second } else { primary };
    let into = dxgi.stored(api, next)?;
    let to = if into.ten { second } else { primary };
    let mut incoming = core::mem::take(&mut into.pipeline);
    let mut outgoing = Pipeline::default();
    dxgi.resident(from)?.swap_state(&mut outgoing);
    dxgi.resident(to)?.swap_state(&mut incoming);
    dxgi.resident(second)?.state = None;
    dxgi.resident(primary)?.state = Some(next);
    outgoing.state = None;
    dxgi.stored(api, old)?.pipeline = outgoing;
    Ok(())
}
