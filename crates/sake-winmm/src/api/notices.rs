//! 装置を進めて通知する、通知のスレッドと通知の届け方。

use sake_winmm_core::wave::header::Turn;
use sake::win::handles::Object;
use crate::cases::WinmmCase;
use sake::win::abi::{self, Guest};
use kome::{Deadline, ProcessId, SignalOp};
use super::super::device::Settled;
use super::super::needs::{self};
use super::super::{Notify, Winmm};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::unsupported;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::{Env, Reply, state};
use super::*;

/// 開いた・閉じたの通知 (呼んだスレッドで、関数から戻る前に届ける)。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn announce(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, message: u32) -> Result<Reply, End> {
    let notify = ctx.dll().waves.get(&handle).map(|wave| wave.notify).ok_or(state("装置が無い"))?;
    match notify {
        Notify::Function { proc_addr, instance } => {
            let args = [handle, message, instance, 0, 0].map(Arg::Value).to_vec();
            Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Value(MMSYSERR_NOERROR) }))
        }
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) | Notify::Thread(_) => {
            deliver(ctx, handle, notify, message, 0)?;
            Ok(Reply::Return(MMSYSERR_NOERROR))
        }
    }
}

/// イベントとウィンドウとスレッドへの通知を届ける (手続きの通知は呼ぶ側が扱う)。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Notify, u32, u32) -> Result<(), End>)]
pub(super) fn deliver(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32, notify: Notify, message: u32, param: u32) -> Result<(), End> {
    match notify {
        Notify::Nothing | Notify::Function { .. } => Ok(()),
        Notify::Event(event) => {
            let (_, core, env) = ctx.parts();
            if let Some(Object::Event(signal)) = core.handles.get(event)
                && signal.rights.changes().is_ok()
            {
                env.kernel.signal(core.process, signal.object, SignalOp::Set(1))?;
            }
            Ok(())
        }
        Notify::Thread(number) => needs::post_to_thread(ctx, number, message, handle, param),
        Notify::Window(hwnd) => needs::post_to_window(ctx, hwnd, message, handle, param),
    }
}

/// 装置を今まで進め、鳴らした音をホストへ渡し、返ったバッファに印を付けて通知する。
/// 手続きの通知は通知のスレッドの列へ積み、そのスレッドを起こす。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Settled, End>)]
pub(super) fn settle(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32) -> Result<Settled, End> {
    let (winmm, core, env) = ctx.parts();
    let now = env.kernel.now();
    let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
    let (progress, settled) = wave.device.advance(now);
    let (notify, wake) = (wave.notify, wave.wake);
    for (data, len) in progress.played {
        let mut bytes = vec![0u8; host_len(len)];
        // ゲストがバッファを外していれば、鳴らす音は無音とみなさずに実行を止める。
        if abi::read_into(core.process, env, Va::new(data), &mut bytes).or_fault()?.is_err() {
            return Err(unsupported("waveOutWrite", WinmmCase::BufferUnreadableBeforePlay));
        }
        env.outputs.push(Output::Sound(Sound::Play { stream: SoundStream(handle), at: now, bytes }));
    }
    for header in progress.done {
        let (winmm, core, env) = ctx.parts();
        mark_done(core.process, env, header)?;
        if let Notify::Function { .. } = notify {
            winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?.calls.push_back((WOM_DONE, header));
            env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
        } else {
            deliver(ctx, handle, notify, WOM_DONE, header)?;
        }
    }
    Ok(settled)
}

/// 返ったバッファの dwFlags: header::DONE を立て、header::IN_QUEUE を下ろす。
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<(), End>)]
pub(super) fn mark_done(process: ProcessId, env: &mut Env<'_>, header: u32) -> Result<(), End> {
    let at = header.wrapping_add(FLAGS_AT);
    let flags = read_words::<1>(process, env, at)?.ok_or(unsupported("waveOutWrite", WinmmCase::WaveHeaderUnreadableBeforeReturn))?;
    let [flags] = flags;
    if !write_word(process, env, at, Turn::Returned.flags(flags))? {
        return Err(unsupported("waveOutWrite", WinmmCase::WaveHeaderUnreadableBeforeReturn));
    }
    Ok(())
}

/// 通知のスレッドを起こす。
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
pub(super) fn wake(ctx: &mut Ctx<'_, '_, Winmm>, handle: u32) -> Result<(), End> {
    let (winmm, core, env) = ctx.parts();
    let wake = winmm.waves.get(&handle).map(|wave| wave.wake).ok_or(state("装置が無い"))?;
    env.kernel.signal(core.process, wake, SignalOp::Set(1))?;
    Ok(())
}

/// 通知のスレッドの一回分: 装置を進めて通知し、手続きの通知があれば呼び、無ければ次の知らせか
/// 次のバッファの返る時刻まで待つ。閉じた装置なら、スレッドを終える。文脈の位置は通知のスレッドの入口。
pub fn serve(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let handle = *ctx.dll().services.get(&thread).ok_or(state("装置の無い通知のスレッド"))?;
    for _ in 0..RETRIES {
        let wave = ctx.dll().waves.get(&handle).ok_or(state("装置が無い"))?;
        if !wave.closed {
            settle(ctx, handle)?;
        }
        let (winmm, core, env) = ctx.parts();
        let wave = winmm.waves.get_mut(&handle).ok_or(state("装置が無い"))?;
        if let (Some((message, param)), Notify::Function { proc_addr, instance }) = (wave.calls.front().copied(), wave.notify) {
            wave.calls.pop_front();
            let args = [handle, message, instance, param, 0].map(Arg::Value).to_vec();
            return Ok(Reply::Call(Callback { target: proc_addr, args, then: Then::Service }));
        }
        if wave.closed {
            let wave = winmm.waves.remove(&handle).ok_or(state("装置が無い"))?;
            winmm.services.remove(&thread);
            env.kernel.release_object(core.process, wave.wake)?;
            env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
            return Ok(Reply::Ended);
        }
        let deadline = match wave.device.next_due() {
            Some(due) => Deadline::At(due),
            None => Deadline::Never,
        };
        if let Some(blocked) = needs::sleep(env, thread, wave.wake, deadline)? {
            return Ok(blocked);
        }
    }
    Err(state("通知のスレッドの待ちが何も無いのに解け続けた"))
}
