//! 知らせのイベント (IAudioClient::SetEventHandle) と、装置の周期ごとにそれを立てるスレッド。
//!
//! 時刻の数え方は [`sake_winmm_core::wasapi::beat`]。

use kome::{Deadline, ObjectId, SignalOp};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle as KernelHandle, Object};
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_save::Save;
use sake_winmm_core::wasapi::beat::Beat;

use super::advance;
use super::client::{NOT_INITIALIZED, client};
use crate::cases::WinmmCase;
use crate::needs::{self, Service};
use crate::Winmm;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;
/// E_UNEXPECTED (二度目の SetEventHandle)。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// AUDCLNT_E_EVENTHANDLE_NOT_EXPECTED。
const HANDLE_NOT_EXPECTED: u32 = 0x8889_0011;
/// 知らせのスレッドが眠れずに回り続ける回数の限り。
const RETRIES: u32 = 64;

/// 一つのクライアントの知らせのスレッド。
#[derive(Debug, Save)]
pub struct Pacer {
    /// クライアントの主なポインタ。手放した後は `None`。
    #[save(1)]
    client: Option<u32>,
    /// アプリのイベント (参照を持つ)。
    #[save(2)]
    event: ObjectId,
    /// スレッドを起こす印。
    #[save(3)]
    wake: ObjectId,
    /// 知らせる時刻。
    #[save(4)]
    beat: Beat,
}

impl Pacer {
    /// クライアント `client` の知らせか。
    pub(super) fn serves(&self, client: u32) -> bool {
        self.client == Some(client)
    }
}

/// IAudioClient::SetEventHandle。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、イベントでないハンドル、知らせを使わないか用意していないクライアントへの無いハンドルなら `End`
/// - 後: NULL は E_INVALIDARG、用意していなければ AUDCLNT_E_NOT_INITIALIZED、知らせを使わないクライアントは AUDCLNT_E_EVENTHANDLE_NOT_EXPECTED、無いハンドルは E_HANDLE、二度目は E_UNEXPECTED。他はイベントを持って知らせのスレッドを作り S_OK @test(sake::guests wasapiflags::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, KernelHandle)) -> Result<Reply, End>)]
pub(super) fn set_event_handle(ctx: &mut Ctx<'_, '_, Winmm>, (this, event): (ComObject, KernelHandle)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::SetEventHandle";
    let client = client(ctx, API, this.0)?;
    if event.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let found = ctx.core().handles.get(event);
    let missing = found.is_none();
    let object = if let Some(Object::Event(event)) = found { Some(event.object) } else { None };
    if object.is_none() && !missing {
        return Err(unsupported(API, WinmmCase::AudioEvent));
    }
    let evented = ctx.dll().audio.streams.get(&client).map(|stream| stream.evented);
    let object = match (evented, object) {
        (None, Some(_)) => return Ok(Reply::Return(NOT_INITIALIZED)),
        (Some(false), Some(_)) => return Ok(Reply::Return(HANDLE_NOT_EXPECTED)),
        (Some(true), None) => return Ok(Reply::Return(E_HANDLE)),
        (None | Some(false), None) => return Err(unsupported(API, WinmmCase::AudioEvent)),
        (Some(true), Some(object)) => object,
    };
    if ctx.dll().audio.pacers.values().any(|pacer| pacer.serves(client)) {
        return Ok(Reply::Return(E_UNEXPECTED));
    }
    let (_, core, env) = ctx.parts();
    env.kernel.retain_object(core.process, object)?;
    let (thread, wake) = needs::spawn_service(ctx, Service::Stream, client)?;
    ctx.dll_mut().audio.pacers.insert(thread, Pacer { client: Some(client), event: object, wake, beat: Beat::Still });
    Ok(Reply::Return(S_OK))
}

/// クライアント `client` の知らせの時計を `turn` で進めて、スレッドを起こす。知らせが無ければ何もしない。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Turn) -> Result<(), End>)]
pub(super) fn turn(ctx: &mut Ctx<'_, '_, Winmm>, client: u32, turn: Turn) -> Result<(), End> {
    let (winmm, core, env) = ctx.parts();
    let now = env.kernel.now();
    let Some(pacer) = winmm.audio.pacers.values_mut().find(|pacer| pacer.serves(client)) else { return Ok(()) };
    match turn {
        Turn::Start => pacer.beat.start(now),
        Turn::Stop => pacer.beat.stop(now),
        Turn::Gone => pacer.client = None,
    }
    let wake = pacer.wake;
    env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// 知らせの時計の変わり目。
#[derive(Clone, Copy, Debug)]
pub(super) enum Turn {
    /// 鳴らし始めた。
    Start,
    /// 止めた。
    Stop,
    /// クライアントを手放した。
    Gone,
}

/// 知らせのスレッドの一回分: 境を過ぎていれば流れを進めてイベントを立て、次の境まで待つ。手放したクライアントのスレッドは終える。
///
/// # 契約
/// - 拒む: 知らせの無いスレッド、眠れずに回り続ければ `End`
/// - 後: 眠るか終わる答え @test(sake::guests wasapiflags::the_default_host_matches_windows)
pub(crate) fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    for _ in 0..RETRIES {
        let (winmm, core, env) = ctx.parts();
        let now = env.kernel.now();
        let pacer = winmm.audio.pacers.get_mut(&thread).ok_or(state("知らせの無いスレッド"))?;
        let Some(client) = pacer.client else {
            let (event, wake) = (pacer.event, pacer.wake);
            winmm.audio.pacers.remove(&thread);
            env.kernel.release_object(core.process, event)?;
            env.kernel.release_object(core.process, wake)?;
            env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
            return Ok(Reply::Ended);
        };
        if pacer.beat.due(now) {
            let event = pacer.event;
            if let Some(stream) = winmm.audio.streams.get_mut(&client) {
                advance(stream, env, client);
            }
            env.kernel.signal(core.process, event, SignalOp::Set(1))?;
            continue;
        }
        let deadline = match pacer.beat.next() {
            Some(at) => Deadline::At(at),
            None => Deadline::Never,
        };
        let wake = pacer.wake;
        if let Some(blocked) = needs::sleep(env, thread, wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("知らせのスレッドの待ちが何も無いのに解け続けた"))
}
