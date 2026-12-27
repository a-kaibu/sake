//! プロセスの xaudio2_9 の状態。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use kome::{Instant, ObjectId, ThreadId};
use sake::end::End;
use sake::host::{SoundFormat, SoundSpeed};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_save::Save;
use sake_xaudio2_core::engine::{Caller, Engine, Time};
use sake_xaudio2_core::voice::{Voice, VoiceId};

use super::cases::Xaudio2Case;
use sake::win::api::unsupported;

/// ソース声がホストへ渡した音の控え。
#[derive(Debug, Save)]
pub(super) struct Heard {
    /// 開いた流れの形式。
    #[save(1)]
    pub(super) open: Option<SoundFormat>,
    /// 流れの速さ。
    #[save(2)]
    pub(super) speed: SoundSpeed,
}

/// 一つの IXAudio2。
#[derive(Debug, Save)]
pub(super) struct Instance {
    /// 参照の数 (IUnknown と共通)。
    #[save(1)]
    pub(super) refs: u32,
    /// IUnknown の番地。初めて求められた時に作る。
    #[save(2)]
    pub(super) unknown: Option<u32>,
    /// 声とエンジンの状態。
    #[save(3)]
    pub(super) engine: Engine,
    /// 鳴らすスレッド。主の声を作った時に作る。
    #[save(4)]
    pub(super) service: Option<ThreadId>,
    /// 拍の終わりを待つスレッドがあるか。
    #[save(5)]
    pub(super) awaited: bool,
    /// GetPerformanceData を前に尋ねた時刻 (作った直後は作った時刻)。
    #[save(6)]
    pub(super) asked: Instant,
    /// ソース声の流れ。
    #[save(7)]
    pub(super) heard: BTreeMap<u32, Heard>,
    /// どの版の IXAudio2 か。
    #[save(8, absent = Generation::Current)]
    pub(super) generation: Generation,
}

/// IXAudio2 の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Generation {
    /// 2.8 と 2.9 (XAudio2Create で作る)。
    #[save(1)]
    Current,
    /// 2.7 (CoCreateInstance で作り、Initialize を呼んでから使う)。
    #[save(2)]
    Legacy {
        /// Initialize を呼んだか。
        #[save(1)]
        initialized: bool,
    },
}

/// 鳴らすスレッドの控え。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Service {
    /// 鳴らすエンジン。片付けたエンジンなら `None`。
    #[save(1)]
    pub(super) engine: Option<u32>,
    /// 起こす印。
    #[save(2)]
    pub(super) wake: ObjectId,
    /// 拍の終わりの印。
    #[save(3)]
    pub(super) rested: ObjectId,
}

/// プロセスの全てのエンジン。
#[derive(Debug, Default, Save)]
pub struct Xaudio2 {
    /// IXAudio2 の番地ごとのエンジン。
    #[save(1)]
    pub(super) engines: BTreeMap<u32, Instance>,
    /// IUnknown の番地から IXAudio2 の番地。
    #[save(2)]
    pub(super) unknowns: BTreeMap<u32, u32>,
    /// 声の番地からエンジンの IXAudio2 の番地。
    #[save(3)]
    pub(super) voices: BTreeMap<u32, u32>,
    /// 鳴らすスレッドごとの控え。
    #[save(4)]
    pub(super) services: BTreeMap<ThreadId, Service>,
    /// 拍の終わりを待っているスレッドの、待った後で行うこと。
    #[save(5)]
    pub(super) resting: BTreeMap<ThreadId, Resting>,
    /// 拍の終わりを待っている、作る途中の効果の列。
    #[save(6, absent = BTreeMap::new())]
    pub(super) building: BTreeMap<ThreadId, super::chain::Build>,
    /// 音量メーターの IXAPO の番地ごとの状態。
    #[save(7, absent = BTreeMap::new())]
    pub(super) meters: BTreeMap<u32, super::meter::Held>,
    /// 音量メーターの IXAPOParameters の番地から IXAPO の番地。
    #[save(8, absent = BTreeMap::new())]
    pub(super) faces: BTreeMap<u32, u32>,
}

/// 拍の終わりを待った後で行うこと。
#[derive(Clone, Copy, Debug, Save)]
pub(super) enum Resting {
    /// IXAudio2::Release。
    #[save(1)]
    Release {
        /// エンジン。
        #[save(1)]
        engine: u32,
    },
    /// IXAudio2::UnregisterForCallbacks。
    #[save(2)]
    Unregister {
        /// エンジン。
        #[save(1)]
        engine: u32,
        /// 受け手。
        #[save(2)]
        listener: u32,
    },
    /// IXAudio2::StopEngine。
    #[save(3)]
    Stop {
        /// エンジン。
        #[save(1)]
        engine: u32,
    },
    /// IXAudio2Voice::DestroyVoice。
    #[save(4)]
    Destroy {
        /// エンジン。
        #[save(1)]
        engine: u32,
        /// 声。
        #[save(2)]
        voice: u32,
    },
    /// 効果の列を外す。作る途中のものは [`Xaudio2::building`] にある。
    #[save(5)]
    Chain {
        /// エンジン。
        #[save(1)]
        engine: u32,
    },
}

/// 今の時刻。
pub(super) const fn time(ctx: &Ctx<'_, '_, Xaudio2>) -> Time {
    Time(ctx.now().nanos())
}

impl Xaudio2 {
    /// 終わったスレッドの、拍の終わりの待ちを忘れる。
    pub(super) fn forget_wait(&mut self, thread: ThreadId) {
        self.resting.remove(&thread);
        self.building.remove(&thread);
    }

    /// エンジン `engine`。
    pub(super) fn instance(&self, engine: u32) -> Result<&Instance, End> {
        self.engines.get(&engine).ok_or(state("XAudio2 のエンジンが無い"))
    }

    /// エンジン `engine` を変えるために借りる。
    pub(super) fn instance_mut(&mut self, engine: u32) -> Result<&mut Instance, End> {
        self.engines.get_mut(&engine).ok_or(state("XAudio2 のエンジンが無い"))
    }
}

/// `this` のエンジンの IXAudio2 の番地 (IUnknown ならその持ち主)。2.7 の Initialize 前のエンジンは、実機が落ちるので止める
/// (呼べる方法は [`any_owner`] を使う)。
pub(super) fn owner(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<u32, End> {
    let engine = any_owner(ctx, api, this)?;
    if ctx.dll().instance(engine)?.generation == (Generation::Legacy { initialized: false }) {
        return Err(unsupported(api, Xaudio2Case::Uninitialized));
    }
    Ok(engine)
}

/// Initialize の前でも呼べる方法の `this` のエンジン。
pub(super) fn any_owner(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<u32, End> {
    let audio = ctx.dll();
    let engine = audio.unknowns.get(&this).copied().absent(Absent::NotFound, this);
    if audio.engines.contains_key(&engine) { Ok(engine) } else { Err(unsupported(api, Xaudio2Case::NotEngine)) }
}

/// 声 `this` のエンジンの番地と声。
pub(super) fn voice<'c>(ctx: &'c Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<(u32, &'c Voice), End> {
    let audio = ctx.dll();
    let engine = audio.voices.get(&this).copied().ok_or(unsupported(api, Xaudio2Case::NotVoice))?;
    let found = audio.instance(engine)?.engine.voice(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?;
    Ok((engine, found))
}

/// 呼び出したスレッドが、エンジン `engine` の鳴らすスレッド (知らせの中) か。
pub(super) fn caller(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<Caller, End> {
    let inside = ctx.dll().instance(engine)?.service == Some(ctx.thread());
    Ok(if inside { Caller::Sound } else { Caller::Other })
}

impl sake::win::ctx::SetsLastError for Xaudio2 {}

/// 主の声がある間の、時計の割り込みの間隔の要求 (ミリ秒)。Windows 実機は、主の声を作ると Sleep(1) が 1 ミリ秒台になり、
/// エンジンを止めても変わらず、主の声を壊すと戻る (guest/xaudiosleep.golden)。
const MASTER_PERIOD: std::num::NonZeroU32 = std::num::NonZeroU32::MIN;

/// 主の声を作ったので、時計の割り込みの間隔を細かくする。
pub(super) fn sharpen_clock(ctx: &mut Ctx<'_, '_, Xaudio2>) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    core.request_period(env.kernel, MASTER_PERIOD)?.ok_or(sake::win::state("時計の分解能の要求が多すぎる"))
}

/// 主の声が無くなったので、時計の割り込みの間隔の要求を下げる。
pub(super) fn relax_clock(ctx: &mut Ctx<'_, '_, Xaudio2>) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    core.withdraw_period(env.kernel, MASTER_PERIOD)?.ok_or(sake::win::state("出していない時計の分解能の要求"))
}
