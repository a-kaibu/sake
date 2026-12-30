//! ID3D11Device1::CreateDeviceContextState と ID3D11DeviceContext1::SwapDeviceContextState。
//!
//! 文脈は今の状態を自分の欄に持ち、状態の物は文脈に入れていない間の状態を持つ。入れ替えはこの二つを取り替える。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::lookup::{self, device, missing};
use super::making::{Making, Which};
use crate::cases::D3d11CoreCase;
use crate::context_state::{Asked, Emulated, Stored, listed_bytes};
use crate::faces::{Face, Iid, iid};
use crate::lives::{Objects, Refused};
use crate::pipeline::Pipeline;

mod exchanging;
pub use exchanging::{Exchanging, SwapDeviceContextState};
#[cfg(test)]
mod tests;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// S_FALSE。
const S_FALSE: u32 = 1;

/// 状態の物の方法の、オブジェクトの表と捨てる文脈とゲストのメモリ。
pub struct Swapping<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 表の失敗を止める形にする。
const fn broken(why: Refused) -> Halt {
    match why {
        Refused::Full => Halt::Exhausted(kome::Resource::Objects),
        Refused::Missing | Refused::NotHeld => missing("DXGI のオブジェクトが無い"),
    }
}

/// 望む IID が真似させる装置。
fn emulated(guest: &mut Guest<'_>, at: Va) -> Result<Option<Emulated>, Halt> {
    match iid(&guest.read::<16>(at)?) {
        Some(Iid::Direct3d10) => Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into())),
        Some(Iid::Later) => Err(Halt::Refused(D3d11CoreCase::LaterInterface.into())),
        Some(Iid::Device | Iid::Device1) => Ok(Some(Emulated::Eleven)),
        Some(Iid::Device10 | Iid::Device10_1) => Ok(Some(Emulated::Ten)),
        Some(_) | None => Ok(None),
    }
}

/// ID3D11Device1::CreateDeviceContextState の引数。
pub type Creating = (ComObject, Flags, Va, Number, Number, Va, Va, Va);

/// 状態の物の面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stating {
    out: u32,
}

/// ID3D11Device1::CreateDeviceContextState。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地
/// - 後: 選んだ段を `chosen` へ書く (作れなければ 0)。作れない引数は E_INVALIDARG、出力先が NULL なら S_FALSE、他は参照 1 の状態の物を書いて S_OK @test(sake_d3d11_core::object::swapping::tests::a_state_is_made_only_for_a_listed_level) @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
pub struct CreateDeviceContextState;

impl Operation for CreateDeviceContextState {
    type Args = Creating;
    type State<'a> = Swapping<'a>;
    type Ask = Making;
    type Next = Stating;

    fn start(mut state: Swapping<'_>, (this, flags, levels, many, sdk, wanted, chosen, out): Self::Args) -> Result<Step<Making, Stating>, Halt> {
        let (owner, found) = device(state.objects, this.0)?;
        let single = !found.multithread();
        let emulated = emulated(&mut state.guest, wanted)?;
        let len = usize::try_from(listed_bytes(many.0)).map_err(|_| missing("段の並びの長さ"))?;
        let bytes = state.guest.read_vec(levels, len)?;
        let listed: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let level = emulated.and_then(|emulated| Asked { flags: flags.0, sdk: sdk.0, levels: &listed, emulated }.chosen(single).map(|level| (level, emulated)));
        if chosen.get() != 0 {
            let told = level.map(|(level, _)| level).absent(Absent::Windows("d3d11ctxstate"), 0);
            state.guest.write(chosen, &told.to_le_bytes())?;
        }
        let Some((level, emulated)) = level else {
            if out.get() != 0 {
                state.guest.write(out, &0u32.to_le_bytes())?;
            }
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        };
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(S_FALSE)));
        }
        if lookup::object_of(state.objects, owner)?.held().len() <= 1 {
            let second = state.objects.place(Kind::Child(Child::Context(Box::default())), vec![owner], Vec::new()).map_err(broken)?;
            state.objects.keep(owner, second).map_err(broken)?;
        }
        let stored = Stored { level, pipeline: Pipeline::default(), ten: emulated == Emulated::Ten };
        let which = Which::New { kind: Box::new(Kind::Child(Child::ContextState(Box::new(stored)))), parents: vec![owner], held: Vec::new() };
        Ok(Step::Ask(Making { which, face: Face::Main, then: None }, Stating { out: out.get() }))
    }

    fn resume(mut state: Swapping<'_>, next: Stating, address: u32) -> Result<Step<Making, Stating>, Halt> {
        state.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
