//! ID3D10Multithread::Enter と Leave。

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Halt, Operation, Step};
use sake_winapi::wait::Woken;

use super::{Held, Hold, Locking, Stepped, done};
use crate::cases::D3d11CoreCase;
use crate::gate::{Entered, Gate, Refused};
use crate::lives::Id;
use crate::object::Kind;
use crate::object::Entering;
use crate::object::lookup::missing;

/// INFINITE。
const INFINITE: u32 = 0xFFFF_FFFF;

/// 装置の錠の方法の途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Entrance {
    /// 合図を待つ。
    Making {
        /// 装置。
        device: Id,
    },
    /// 渡されるのを待つ。
    Parked,
    /// 合図を消すか立てるのを待つ。
    Signalled,
}

/// 面 `this` (装置か直ちの文脈の ID3D10Multithread) の装置の番号。
fn locked_device(state: &Locking<'_>, this: ComObject) -> Result<Id, Halt> {
    let id = state.objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    state.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))
}

/// 装置 `device` の錠。
fn gate<'a>(state: &'a mut Locking<'_>, device: Id) -> Result<&'a mut Gate<ThreadId>, Halt> {
    match &mut state.objects.get_mut(device).ok_or_else(|| missing("DXGI のオブジェクトが無い"))?.kind {
        Kind::Device(found) => Ok(&mut found.gate),
        Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Child(_) => Err(missing("装置の番号の相手が装置でない")),
    }
}

/// ID3D10Multithread::Enter。
///
/// # 契約
/// - 拒む: 面でないか、重ねた回数が尽きる
/// - 後: 装置の錠を取る。他のスレッドが持っていれば、渡されるまで止まる @test(sake_d3d11_core::object::locking::tests::a_second_thread_waits_for_the_gate) @test(sake::guests d3d10mt::the_default_host_matches_windows)
pub struct Enter;

impl Operation for Enter {
    type Args = (ComObject,);
    type State<'a> = Locking<'a>;
    type Ask = Hold;
    type Next = Entrance;

    fn start(mut state: Locking<'_>, (this,): Self::Args) -> Stepped<Entrance> {
        let device = locked_device(&state, this)?;
        let thread = state.thread;
        match gate(&mut state, device)?.enter(thread) {
            Ok(Entered::Taken) => done(0),
            Ok(Entered::Queued) => Ok(Step::Ask(Hold::Create, Entrance::Making { device })),
            Err(Refused::TooDeep) => Err(Halt::Refused(D3d11CoreCase::TooDeep.into())),
            Err(Refused::NotHeld) => Err(missing("入る錠が持ち主でないと断った")),
        }
    }

    fn resume(state: Locking<'_>, next: Entrance, held: Held) -> Stepped<Entrance> {
        match (next, held) {
            (Entrance::Making { device }, Held::Made(wake)) => {
                state.entering.insert(state.thread, Entering { device, wake });
                Ok(Step::Ask(Hold::Park { signal: wake, millis: INFINITE }, Entrance::Parked))
            }
            (Entrance::Parked, Held::Woken(Woken::Refused)) => Err(Halt::Exhausted(kome::Resource::Objects)),
            (Entrance::Parked, Held::Woken(_)) => {
                let entering = state.entering.remove(&state.thread).ok_or_else(|| missing("錠を待っていないスレッドが起きた"))?;
                Ok(Step::Ask(Hold::Release(entering.wake), Entrance::Signalled))
            }
            (Entrance::Signalled, Held::Done) => done(0),
            (Entrance::Making { .. } | Entrance::Parked | Entrance::Signalled, _) => Err(missing("錠の待ちの続きに合わない知らせ")),
        }
    }
}

/// ID3D10Multithread::Leave。
///
/// # 契約
/// - 拒む: 面でないか、錠を持っていない
/// - 後: 一度放す。空いて待つスレッドがあれば、先頭に渡して起こす @test(sake_d3d11_core::object::locking::tests::a_second_thread_waits_for_the_gate) @test(sake::guests d3d10mt::the_default_host_matches_windows)
pub struct Leave;

impl Operation for Leave {
    type Args = (ComObject,);
    type State<'a> = Locking<'a>;
    type Ask = Hold;
    type Next = Entrance;

    fn start(mut state: Locking<'_>, (this,): Self::Args) -> Stepped<Entrance> {
        let device = locked_device(&state, this)?;
        let thread = state.thread;
        let next = match gate(&mut state, device)?.leave(thread) {
            Ok(next) => next,
            Err(Refused::NotHeld) => return Err(Halt::Refused(D3d11CoreCase::NotHeld.into())),
            Err(Refused::TooDeep) => return Err(missing("出る錠が重ね過ぎと断った")),
        };
        let Some(next) = next else { return done(0) };
        let wake = state.entering.get(&next).ok_or_else(|| missing("錠を渡すスレッドの合図が無い"))?.wake;
        Ok(Step::Ask(Hold::Set(wake), Entrance::Signalled))
    }

    fn resume(_: Locking<'_>, next: Entrance, _: Held) -> Stepped<Entrance> {
        match next {
            Entrance::Signalled => done(0),
            Entrance::Making { .. } | Entrance::Parked => Err(missing("錠を出る続きに合わない知らせ")),
        }
    }
}
