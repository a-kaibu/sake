//! 文脈の状態の入れ替え。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Swapping, broken};
use crate::cases::D3d11CoreCase;
use crate::context_state::Stored;
use crate::faces::Face;
use crate::lives::{Id, Objects};
use crate::object::Kind;
use crate::object::binding::Sealing;
use crate::object::child::Child;
use crate::object::lookup::{self, context, missing};
use crate::object::making::{Making, Which};
use crate::pipeline::Pipeline;

/// 入れ替えの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Exchanging {
    /// 前の状態の面の番地を待つ。
    Shown {
        /// 文脈の装置。
        device: Id,
        /// 文脈。
        context: Id,
        /// 前の状態の物。
        old: Id,
        /// 次の状態の物。
        next: Id,
        /// 番地の置き場。
        previous: u32,
    },
    /// 前の状態の内の参照を手放すのを待つ。
    Dropped,
}

/// 一歩。
type Exchanged = Result<Step<Sealing, Exchanging>, Halt>;

/// 文脈 `id` の状態を、呼び出しが効くかによらず書き換える。
fn resident(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Pipeline<Id>, Halt> {
    match &mut objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Child(Child::Context(pipeline)) => Ok(pipeline),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(missing("直ちの文脈でないオブジェクト")),
    }
}

/// 状態の物 `id` の中身。
fn stored(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Stored<Id>, Halt> {
    match &mut objects.get_mut(id).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Child(Child::ContextState(stored)) => Ok(stored),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => Err(Halt::Refused(D3d11CoreCase::ContextState.into())),
    }
}

/// 文脈の状態を物 `old` へ返し、物 `next` の状態を入れる。状態は、その形の面の呼び出しが効く文脈が持つ。
///
/// `primary` の状態の番号は `next` になる。`next` の状態は、D3D10 の形なら二つ目の文脈、他は直ちの文脈にある。
fn move_state(objects: &mut Objects<Kind>, (device, primary): (Id, Id), (old, next): (Id, Id)) -> Result<(), Halt> {
    let second = lookup::object_of(objects, device)?.held().get(1).copied().ok_or_else(|| missing("装置の二つ目の文脈が無い"))?;
    let from = if stored(objects, old)?.ten { second } else { primary };
    let into = stored(objects, next)?;
    let to = if into.ten { second } else { primary };
    let mut incoming = core::mem::take(&mut into.pipeline);
    let mut outgoing = Pipeline::default();
    resident(objects, from)?.swap_state(&mut outgoing);
    resident(objects, to)?.swap_state(&mut incoming);
    resident(objects, second)?.state = None;
    resident(objects, primary)?.state = Some(next);
    outgoing.state = None;
    stored(objects, old)?.pipeline = outgoing;
    Ok(())
}

/// 状態を入れ替え、前の状態の物の内の参照を手放すよう頼む。
fn finish(state: Swapping<'_>, held: (Id, Id), (old, next): (Id, Id)) -> Exchanged {
    if old == next {
        return Ok(Step::Done(Answer::new(0)));
    }
    state.objects.hold(next).map_err(broken)?;
    move_state(state.objects, held, (old, next))?;
    Ok(Step::Ask(Sealing::Drop(vec![old]), Exchanging::Dropped))
}

/// ID3D11DeviceContext1::SwapDeviceContextState。
///
/// # 契約
/// - 拒む: 文脈でないか、この装置の状態の物でないか、D3D10 の装置の文脈 ([`D3d11CoreCase::ContextStateOfTen`]) か、書けない出力先
/// - 後: 文脈の状態は `next` の状態になり、`previous` は前の状態の物で参照が一つ増える。NULL の `next` と遅延コンテキストは何も変えず、`previous` に NULL を書く @test(sake_d3d11_core::object::swapping::tests::swapping_twice_returns_the_first_state) @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
pub struct SwapDeviceContextState;

impl Operation for SwapDeviceContextState {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = Swapping<'a>;
    type Ask = Sealing;
    type Next = Exchanging;

    fn start(mut state: Swapping<'_>, (this, next, previous): Self::Args) -> Exchanged {
        let context = context(state.objects, this.0)?;
        let device = state.objects.above(context, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
        let Kind::Device(found) = &lookup::object_of(state.objects, device)?.kind else { return Err(missing("装置の番号の相手が装置でない")) };
        if found.is_ten() {
            return Err(Halt::Refused(D3d11CoreCase::ContextStateOfTen.into()));
        }
        let level = found.level();
        let deferred = matches!(&lookup::object_of(state.objects, context)?.kind, Kind::Child(Child::Deferred(_)));
        if next.0 == 0 || deferred {
            if previous.get() != 0 {
                state.guest.write(previous, &0u32.to_le_bytes())?;
            }
            return Ok(Step::Done(Answer::new(0)));
        }
        let next = state.objects.id(next.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
        if state.objects.above(next, |kind| matches!(kind, Kind::Device(_))) != Some(device) {
            return Err(Halt::Refused(D3d11CoreCase::ContextState.into()));
        }
        stored(state.objects, next)?;
        // 今の状態の番号は直ちの文脈が持つ。
        let current = lookup::pipeline(state.objects, context)?.state;
        let old = if let Some(old) = current {
            old
        } else {
            let made = Stored { level, pipeline: Pipeline::default(), ten: false };
            let old = state.objects.place(Kind::Child(Child::ContextState(Box::new(made))), vec![device], Vec::new()).map_err(broken)?;
            state.objects.hold(old).map_err(broken)?;
            old
        };
        if old == next && current.is_none() {
            return Err(missing("作ったばかりの状態が次の状態と同じ"));
        }
        if previous.get() != 0 {
            let which = Which::Known(old);
            return Ok(Step::Ask(Sealing::Show(Making { which, face: Face::Main, then: None }), Exchanging::Shown { device, context, old, next, previous: previous.get() }));
        }
        finish(state, (device, context), (old, next))
    }

    fn resume(mut state: Swapping<'_>, next: Exchanging, address: u32) -> Exchanged {
        match next {
            Exchanging::Shown { device, context, old, next, previous } => {
                state.guest.write(Va::new(previous), &address.to_le_bytes())?;
                finish(state, (device, context), (old, next))
            }
            Exchanging::Dropped => Ok(Step::Done(Answer::new(0))),
        }
    }
}
