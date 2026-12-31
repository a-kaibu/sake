//! プロセスの xaudio2_9 の状態。

use sake_xaudio2_core::queries::VoiceCase;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_xaudio2_core::engine::{Caller, Time};
use sake_xaudio2_core::state;
use sake::win::step::Guest;
use sake_xaudio2_core::queries::Looking;
use sake_xaudio2_core::control::{Controlling, Effects};
use sake_xaudio2_core::control::resting::Rest;
use sake_xaudio2_core::control::objects::{Make, Object};
use sake::win::callback::{Arg, Callback};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_winapi::wait::{Wait, Woken};
use sake::win::ole32::com::Interface;
use kome::SignalOp;
use sake_save::Save;
use sake_xaudio2_core::voice::{Voice, VoiceId};

use sake::win::api::unsupported;

/// プロセスの全てのエンジン ([`state::Xaudio2`])。効果の列を作る途中の控えは [`super::chain::Build`]。
#[derive(Debug, Default, Save)]
pub struct Xaudio2(state::Xaudio2<super::chain::Build>);

impl std::ops::Deref for Xaudio2 {
    type Target = state::Xaudio2<super::chain::Build>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Xaudio2 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Xaudio2 {
    /// エンジン `engine`。
    pub(super) fn instance(&self, engine: u32) -> Result<&Instance, End> {
        self.0.instance(engine).ok_or(sake::win::state("XAudio2 のエンジンが無い"))
    }

    /// エンジン `engine` を変えるために借りる。
    pub(super) fn instance_mut(&mut self, engine: u32) -> Result<&mut Instance, End> {
        self.0.instance_mut(engine).ok_or(sake::win::state("XAudio2 のエンジンが無い"))
    }
}
pub(super) use sake_xaudio2_core::state::{Generation, Heard, Instance, Resting, Service};

/// 声を尋ねる方法の借りるもの。
pub(super) fn looking<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>) -> Looking<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Looking { guest: Guest::new(env, process), engines: &dll.0.engines, voices: &dll.0.voices }
}

/// 声を変える方法の借りるもの。
pub(crate) fn controlling<'a>(ctx: &'a mut Ctx<'_, '_, Xaudio2>) -> Controlling<'a> {
    let (process, now, thread) = (ctx.process(), time(ctx), ctx.thread());
    let (dll, _, env) = ctx.parts();
    let audio = &mut dll.0;
    Controlling { guest: Guest::new(env, process), engines: &mut audio.engines, unknowns: &mut audio.unknowns, voices: &audio.voices, services: &audio.services, now, thread }
}

/// 今の時刻。
pub(super) const fn time(ctx: &Ctx<'_, '_, Xaudio2>) -> Time {
    Time(ctx.now().nanos())
}

/// `this` のエンジンの IXAudio2 の番地 (IUnknown ならその持ち主)。2.7 の Initialize 前のエンジンは、実機が落ちるので止める
/// (呼べる方法は [`any_owner`] を使う)。
pub(super) fn owner(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<u32, End> {
    let audio = ctx.dll();
    sake_xaudio2_core::control::engine::owner(&audio.engines, &audio.unknowns, this).map_err(|case| unsupported(api, case))
}

/// Initialize の前でも呼べる方法の `this` のエンジン。
pub(super) fn any_owner(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<u32, End> {
    let audio = ctx.dll();
    sake_xaudio2_core::control::engine::any_owner(&audio.engines, &audio.unknowns, this).map_err(|case| unsupported(api, case))
}

/// 声 `this` のエンジンの番地と声。
pub(super) fn voice<'c>(ctx: &'c Ctx<'_, '_, Xaudio2>, api: &'static str, this: u32) -> Result<(u32, &'c Voice), End> {
    let audio = ctx.dll();
    let engine = audio.voices.get(&this).copied().ok_or(unsupported(api, VoiceCase::NotVoice))?;
    let found = audio.instance(engine)?.engine.voice(VoiceId(this)).ok_or(sake::win::state("XAudio2 の声が無い"))?;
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

impl Carry<Xaudio2> for Effects {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Xaudio2>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        if let Some(wake) = self.wake {
            ctx.raise_signal(wake)?;
        }
        Ok(match self.call {
            Some(call) => Carried::Later(sake::win::Reply::Call(Callback { target: call.target, args: call.args.into_iter().map(Arg::Value).collect(), then: keep.then() })),
            None => Carried::Now((), keep),
        })
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Ok(())
    }
}

impl Carry<Xaudio2> for Rest {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Xaudio2>, keep: Keep<N>) -> Result<Carried<Woken, N>, End> {
        if let Some(rested) = self.lower {
            let process = ctx.process();
            ctx.env().kernel.signal(process, rested, SignalOp::Set(0))?;
        }
        match self.wait.carry(ctx, keep)? {
            Carried::Now(..) => Err(sake::win::state("下ろした拍の終わりの印が立っていた")),
            Carried::Later(reply) => Ok(Carried::Later(reply)),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Woken, End> {
        <Wait as Carry<Xaudio2>>::received(arrived)
    }
}

/// 作るオブジェクトの仮想関数の表。
pub(super) const fn interface_of(object: Object) -> &'static Interface {
    match object {
        Object::Engine => &super::vtables::IXAUDIO2,
        Object::Unknown { legacy: false } => &super::vtables::IXAUDIO2_UNKNOWN,
        Object::Unknown { legacy: true } => &super::legacy_vtables::IXAUDIO2_UNKNOWN,
    }
}

impl Carry<Xaudio2> for Make {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Xaudio2>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(ctx.com_object(interface_of(self.0))?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("XAudio2 の区画の頼みは待たない"))
    }
}
