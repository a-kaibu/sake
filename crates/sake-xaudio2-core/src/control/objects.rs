//! COM のオブジェクトの区画を使う方法: XAudio2Create、XAudio2CreateWithVersionInfo、IXAudio2::QueryInterface。区画を作ることは呼ぶ側に
//! 頼む。

use kome::Instant;
use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::engine::{EngineCase, any_owner};
use super::{Controlling, REFUSED, S_OK, instance_mut};
use crate::args::{CreateFlags, NtdiVersion, Processor};
use crate::engine::{Engine, Idling};
use crate::quantum::Quantum;
use crate::state::{Generation, Instance};

/// IID_IUnknown。
pub const IID_IUNKNOWN: [u8; 16] = guid(0x0000_0000_0000_0000_C000_0000_0000_0046);
/// IID_IXAudio2 (2.9)。
const IID_IXAUDIO2: [u8; 16] = guid(0x2B02_E3CF_2E0B_4EC3_BE45_1B2A_3FE7_210D);
/// IID_IXAudio2 (2.7)。
pub const IID_IXAUDIO27: [u8; 16] = guid(0x8BCF_1F58_9FE7_4583_8AC6_E2AD_C465_C8BB);
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// XAUDIO2_DEBUG_ENGINE。
const DEBUG: u32 = 1;
/// XAUDIO2_STOP_ENGINE_WHEN_IDLE。
const IDLES: u32 = 0x2000;
/// XAUDIO2_1024_QUANTUM。
const LONG_QUANTUM: u32 = 0x8000;

/// 版ごとの IXAudio2 の IID。
///
/// # 契約
/// - 後: 版の IID @test(prop_objects_are_made_once)
#[must_use]
pub const fn iid_of(generation: Generation) -> [u8; 16] {
    match generation {
        Generation::Current => IID_IXAUDIO2,
        Generation::Legacy { .. } => IID_IXAUDIO27,
    }
}

/// 作ったばかりのエンジン。参照の数は 1。
///
/// # 契約
/// - 後: 参照の数は 1 で、声もスレッドも無い @test(prop_objects_are_made_once)
#[must_use]
pub const fn fresh(engine: Engine, generation: Generation, asked: Instant) -> Instance {
    Instance { refs: 1, unknown: None, engine, service: None, awaited: false, asked, heard: BTreeMap::new(), generation }
}

/// 作る COM のオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    /// 2.9 の IXAudio2。
    Engine,
    /// エンジンの IUnknown。
    Unknown {
        /// 2.7 のエンジンか。
        legacy: bool,
    },
}

/// 区画を作る頼み。答えは番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Make(pub Object);

impl Ask for Make {
    type Reply = u32;
}

/// XAudio2Create の作るエンジン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// 出力先。
    out: Va,
    /// 旗。
    flags: u32,
}

/// XAudio2Create の引数を確かめて、区画を頼む。出力先が NULL か知らない旗なら、出力先と最後のエラーを残して
/// XAUDIO2_E_INVALID_CALL。
const fn begin(out: Va, flags: u32) -> Step<Make, Made> {
    if out.get() == 0 || flags & !(DEBUG | IDLES | LONG_QUANTUM) != 0 {
        return Step::Done(Answer::new(REFUSED));
    }
    Step::Ask(Make(Object::Engine), Made { out, flags })
}

/// 作った区画 `address` を出力先へ書いて、エンジンを覚える。最後のエラーは 0。
fn keep(mut state: Controlling<'_>, Made { out, flags }: Made, address: u32) -> Result<Step<Make, Made>, Halt> {
    state.guest.write(out, &address.to_le_bytes())?;
    let quantum = if flags & LONG_QUANTUM == 0 { Quantum::Hundredth } else { Quantum::Thousand24 };
    let idling = if flags & IDLES == 0 { Idling::Ticks } else { Idling::Stops };
    state.engines.insert(address, fresh(Engine::new(quantum, idling), Generation::Current, Instant::from_nanos(state.now.0)));
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, S_OK)))
}

/// XAudio2Create。
pub struct Create;

impl Operation for Create {
    type Args = (Va, CreateFlags, Processor);
    type State<'a> = Controlling<'a>;
    type Ask = Make;
    type Next = Made;

    fn start(_: Controlling<'_>, (out, CreateFlags(flags), Processor(_processor)): Self::Args) -> Result<Step<Make, Made>, Halt> {
        Ok(begin(out, flags))
    }

    fn resume(state: Controlling<'_>, made: Made, address: u32) -> Result<Step<Make, Made>, Halt> {
        keep(state, made, address)
    }
}

/// XAudio2CreateWithVersionInfo — 使う Windows の版 (NTDDI) を添えて作る。版に依らない。
pub struct CreateWithVersion;

impl Operation for CreateWithVersion {
    type Args = (Va, CreateFlags, Processor, NtdiVersion);
    type State<'a> = Controlling<'a>;
    type Ask = Make;
    type Next = Made;

    fn start(_: Controlling<'_>, (out, CreateFlags(flags), Processor(_processor), NtdiVersion(_version)): Self::Args) -> Result<Step<Make, Made>, Halt> {
        Ok(begin(out, flags))
    }

    fn resume(state: Controlling<'_>, made: Made, address: u32) -> Result<Step<Make, Made>, Halt> {
        Create::resume(state, made, address)
    }
}

/// QueryInterface の書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queried {
    /// エンジン。
    engine: u32,
    /// 出力先。
    out: Va,
}

/// 参照を一つ増やして `found` を出力先へ書く。
fn hand(state: &mut Controlling<'_>, Queried { engine, out }: Queried, found: u32) -> Result<Step<Make, Queried>, Halt> {
    let held = instance_mut(state, engine)?;
    held.refs = held.refs.saturating_add(1);
    state.guest.write(out, &found.to_le_bytes())?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IXAudio2::QueryInterface — IXAudio2 は同じエンジン、IUnknown はエンジンに一つの別のポインタ。
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, Va);
    type State<'a> = Controlling<'a>;
    type Ask = Make;
    type Next = Queried;

    fn start(mut state: Controlling<'_>, (this, iid, out): Self::Args) -> Result<Step<Make, Queried>, Halt> {
        let engine = any_owner(state.engines, state.unknowns, this.0).map_err(|case: EngineCase| Halt::Refused(case.into()))?;
        state.guest.write(out, &[0; 4])?;
        let wanted = state.guest.read::<16>(iid)?;
        let held = instance_mut(&mut state, engine)?;
        let (generation, unknown) = (held.generation, held.unknown);
        let queried = Queried { engine, out };
        match wanted {
            IID_IUNKNOWN => match unknown {
                Some(known) => hand(&mut state, queried, known),
                None => Ok(Step::Ask(Make(Object::Unknown { legacy: generation != Generation::Current }), queried)),
            },
            wanted if wanted == iid_of(generation) => hand(&mut state, queried, engine),
            _ => Ok(Step::Done(Answer::new(E_NOINTERFACE))),
        }
    }

    fn resume(mut state: Controlling<'_>, queried: Queried, address: u32) -> Result<Step<Make, Queried>, Halt> {
        state.unknowns.insert(address, queried.engine);
        instance_mut(&mut state, queried.engine)?.unknown = Some(address);
        hand(&mut state, queried, address)
    }
}
