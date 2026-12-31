//! IXAudio2 の方法のうち、声を作らず、拍の終わりも待たないもの (参照、知らせの受け手、始める、まとめた変更、測った値、2.7 の装置と
//! Initialize)。

use kome::Instant;
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Controlling, NO_SET, Outcome, REFUSED, Request, S_OK, caller, instance_mut, operation_set};
use crate::args::{CreateFlags, DeviceIndex, EngineRef, ListenerRef, OperationArg, Processor};
use crate::engine::{Caller, Idling, Time};
use crate::state::{Generation, Instance};
use crate::voice::Listener;

/// 出力の装置の数。
const DEVICES: u32 = 1;
/// 装置の番号の文字列 (winmm と dsound の既定の終端と同じ)。
const DEVICE_ID: &str = "{0.0.0.00000000}.{73616b65-0000-4000-8000-000000000001}";
/// 装置の表示の名前。
const DEVICE_NAME: &str = "Speakers (sake Audio Device)";
/// GlobalDefaultDevice (XAUDIO2_DEVICE_ROLE)。
const EVERY_ROLE: u32 = 0xF;
/// XAUDIO2_DEVICE_DETAILS の名前の欄の、WCHAR の数のバイト。
const NAME_BYTES: usize = 512;
/// 装置の形式 (WAVEFORMATEXTENSIBLE): 2 チャンネル 48000 Hz の 32 ビット整数 (guest/xaudio27.golden)。
const DEVICE_FORMAT: [u8; 40] = [
    0xFE, 0xFF, 2, 0, 0x80, 0xBB, 0, 0, 0x00, 0xDC, 0x05, 0, 8, 0, 32, 0, 22, 0, 32, 0, 3, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
];

sake_core::cases! {
    /// IXAudio2 の方法の、扱わない使い方。
    EngineCase {
        NotEngine = "IXAudio2 でないポインタ",
        Uninitialized = "Initialize の前の 2.7 のエンジンの、装置を調べる他の方法",
        InitializedTwice = "2.7 のエンジンの二度目の Initialize (実機は落ちる)",
        IdleStopListener = "XAUDIO2_STOP_ENGINE_WHEN_IDLE で作ったエンジンの知らせの受け手",
    }
}

/// Initialize の前でも呼べる方法の `this` のエンジン。`this` は IXAudio2 か IUnknown。
///
/// # 契約
/// - 後: 返す番地は `engines` にある @test(prop_engine_requests_answer)
///
/// # Errors
///
/// どちらでもなければ [`EngineCase::NotEngine`]。
pub fn any_owner(engines: &BTreeMap<u32, Instance>, unknowns: &BTreeMap<u32, u32>, this: u32) -> Result<u32, EngineCase> {
    let engine = unknowns.get(&this).copied().absent(Absent::NotFound, this);
    if engines.contains_key(&engine) { Ok(engine) } else { Err(EngineCase::NotEngine) }
}

/// `this` のエンジン。2.7 の Initialize 前のエンジンは、実機が落ちるので止める。
///
/// # 契約
/// - 後: 返すエンジンは使える @test(prop_engine_requests_answer)
///
/// # Errors
///
/// [`any_owner`] の失敗か [`EngineCase::Uninitialized`]。
pub fn owner(engines: &BTreeMap<u32, Instance>, unknowns: &BTreeMap<u32, u32>, this: u32) -> Result<u32, EngineCase> {
    let engine = any_owner(engines, unknowns, this)?;
    let uninitialized = engines.get(&engine).is_some_and(|held| held.generation == Generation::Legacy { initialized: false });
    if uninitialized { Err(EngineCase::Uninitialized) } else { Ok(engine) }
}

/// 状態を変えて、鳴らすスレッドを起こして S_OK を返す。
const fn woken(engine: u32) -> Outcome {
    Outcome::Changed { engine, voice: 0, tell: None, answer: S_OK }
}

/// `this` のエンジンを、呼べる方法で借りる。
fn usable(state: &Controlling<'_>, this: u32) -> Result<u32, Halt> {
    owner(state.engines, state.unknowns, this).map_err(|case| Halt::Refused(case.into()))
}

/// `this` のエンジンを、Initialize の前でも呼べる方法で借りる。
fn any_usable(state: &Controlling<'_>, this: u32) -> Result<u32, Halt> {
    any_owner(state.engines, state.unknowns, this).map_err(|case| Halt::Refused(case.into()))
}

/// `out` へ書いて S_OK。
fn put(state: &mut Controlling<'_>, out: Va, bytes: &[u8]) -> Result<Outcome, Halt> {
    state.guest.write(out, bytes)?;
    Ok(Outcome::Answer(S_OK))
}

/// IXAudio2::AddRef。
pub struct AddRef;

impl Request for AddRef {
    type Args = (EngineRef,);

    fn run(state: &mut Controlling<'_>, (EngineRef(this),): Self::Args) -> Result<Outcome, Halt> {
        let engine = any_usable(state, this)?;
        let held = instance_mut(state, engine)?;
        held.refs = held.refs.saturating_add(1);
        Ok(Outcome::Answer(held.refs))
    }
}

/// IXAudio2::RegisterForCallbacks — 受け手は足した順に呼び、同じものは二度呼ぶ。
pub struct Register;

impl Request for Register {
    type Args = (EngineRef, ListenerRef);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), ListenerRef(listener)): Self::Args) -> Result<Outcome, Halt> {
        let engine = usable(state, this)?;
        if listener == 0 || caller(state, engine)? == Caller::Sound {
            return Ok(Outcome::Answer(REFUSED));
        }
        let held = instance_mut(state, engine)?;
        if held.engine.idling() == Idling::Stops {
            return Err(Halt::Refused(EngineCase::IdleStopListener.into()));
        }
        held.engine.register(Listener(listener));
        Ok(woken(engine))
    }
}

/// IXAudio2::StartEngine。
pub struct StartEngine;

impl Request for StartEngine {
    type Args = (EngineRef,);

    fn run(state: &mut Controlling<'_>, (EngineRef(this),): Self::Args) -> Result<Outcome, Halt> {
        let engine = usable(state, this)?;
        if caller(state, engine)? == Caller::Sound {
            return Ok(Outcome::Answer(REFUSED));
        }
        let now = state.now;
        instance_mut(state, engine)?.engine.start(now);
        Ok(woken(engine))
    }
}

/// IXAudio2::CommitChanges — 組 0 は全ての組。
pub struct Commit;

impl Request for Commit {
    type Args = (EngineRef, OperationArg);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), OperationArg(set)): Self::Args) -> Result<Outcome, Halt> {
        let engine = usable(state, this)?;
        if set == NO_SET {
            return Ok(Outcome::Answer(REFUSED));
        }
        let (from, now) = (caller(state, engine)?, state.now);
        instance_mut(state, engine)?.engine.commit(operation_set(set), from, now);
        Ok(woken(engine))
    }
}

/// IXAudio2::GetPerformanceData — XAUDIO2_PERFORMANCE_DATA の 64 バイト。計算は仮想の時計を進めないので音の計算の刻みは 0、
/// 全体の刻みは前に尋ねてから進んだ時計の刻み (一刻みは 1 ナノ秒)。途切れの数は 0。
pub struct Performance;

impl Request for Performance {
    type Args = (EngineRef, Va);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), out): Self::Args) -> Result<Outcome, Halt> {
        let engine = usable(state, this)?;
        if out.get() == 0 {
            return Ok(Outcome::Answer(S_OK));
        }
        let now = state.now;
        let held = instance_mut(state, engine)?;
        let census = held.engine.census();
        let ticks = now.since(Time(held.asked.nanos()));
        held.asked = Instant::from_nanos(now.0);
        let count = |number: usize| u32::try_from(number).map_err(|_| Halt::Broken(Broken::State("声が多すぎる")));
        let words = [0, 0, 0, census.latency.0, 0, count(census.active)?, count(census.sources)?, count(census.submixes)?, count(census.active)?, count(census.matrices)?, 0, 0];
        let mut bytes: Vec<u8> = [0u64, ticks].iter().flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
        put(state, out, &bytes)
    }
}

/// IXAudio2::SetDebugConfiguration — 製品の xaudio2_9.dll は記録を出さず、答えも無い。
pub struct DebugConfiguration;

impl Request for DebugConfiguration {
    type Args = (EngineRef, Va, Va);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), _configuration, _reserved): Self::Args) -> Result<Outcome, Halt> {
        usable(state, this)?;
        Ok(Outcome::Answer(S_OK))
    }
}

/// IXAudio2::GetDeviceCount (2.7)。
pub struct DeviceCount;

impl Request for DeviceCount {
    type Args = (EngineRef, Va);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), out): Self::Args) -> Result<Outcome, Halt> {
        any_usable(state, this)?;
        put(state, out, &DEVICES.to_le_bytes())
    }
}

/// 名前の欄: UTF-16 の文字列と、残りは 0。
fn name_field(name: &str) -> Vec<u8> {
    let mut bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.resize(NAME_BYTES, 0);
    bytes
}

/// IXAudio2::GetDeviceDetails (2.7) — XAUDIO2_DEVICE_DETAILS。
pub struct DeviceDetails;

impl Request for DeviceDetails {
    type Args = (EngineRef, DeviceIndex, Va);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), DeviceIndex(index), out): Self::Args) -> Result<Outcome, Halt> {
        any_usable(state, this)?;
        if index >= DEVICES {
            return Ok(Outcome::Answer(REFUSED));
        }
        let mut bytes = name_field(DEVICE_ID);
        bytes.extend(name_field(DEVICE_NAME));
        bytes.extend_from_slice(&EVERY_ROLE.to_le_bytes());
        bytes.extend_from_slice(&DEVICE_FORMAT);
        put(state, out, &bytes)
    }
}

/// IXAudio2::Initialize (2.7) — 旗とプロセッサの指定はどの値でも受ける (guest/xaudio27.golden)。
pub struct Initialize;

impl Request for Initialize {
    type Args = (EngineRef, CreateFlags, Processor);

    fn run(state: &mut Controlling<'_>, (EngineRef(this), CreateFlags(_flags), Processor(_processor)): Self::Args) -> Result<Outcome, Halt> {
        let engine = any_usable(state, this)?;
        let held = instance_mut(state, engine)?;
        if held.generation != (Generation::Legacy { initialized: false }) {
            return Err(Halt::Refused(EngineCase::InitializedTwice.into()));
        }
        held.generation = Generation::Legacy { initialized: true };
        Ok(Outcome::Answer(S_OK))
    }
}
