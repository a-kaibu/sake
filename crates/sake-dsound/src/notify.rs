//! IDirectSoundNotify — 位置と停止の通知。

mod scanning;
use self::scanning::{scan_mode};
use sake_dsound_core::{clock, cursor};
use sake_dsound_core::notify::{STOP, Watching};
use sake_save::Save;
use sake_num::{Absent, OrAbsent as _};
use crate::cases::DsoundCase;
use sake::win::ole32::com::IID_IUNKNOWN;
use super::api::{DS_OK, E_NOINTERFACE, IID_IDIRECTSOUNDNOTIFY, dobject, dnew_object, dread, dretain, dwrite};
use super::Kind;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Loans, enter};
use super::Dsound;
use sake::win::api::{At, unsupported};
use sake::win::{Env, Reply, Windows, state};

const API: &str = "IDirectSoundNotify";

/// QueryInterface — 実機: 自身は同じポインタ、IUnknown は別の facade。
///
/// # 契約
/// - 拒む: 読めない IID・書けない出力先なら `End`
/// - 後: IID_IDirectSoundNotify は本体、IID_IUnknown は facade、他は NULL と E_NOINTERFACE @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn query_interface_notify(ctx: &mut Ctx<'_, '_, Dsound>, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted = dread(ctx, API, iid, 16)?;
    if matches!(dobject(ctx, API, this)?, Kind::Notify { .. }) {
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(ctx, API, this)?;
            dwrite(ctx, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IUNKNOWN {
            let addr = dnew_object(ctx, &super::vtables::IDIRECTSOUNDNOTIFY_UNKNOWN, Kind::NotifyUnknown { notify: this })?;
            dwrite(ctx, API, out, &addr.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    } else if let Kind::NotifyUnknown { notify } = dobject(ctx, API, this)? {
        let notify = *notify;
        if wanted == IID_IUNKNOWN {
            dretain(ctx, API, this)?;
            dwrite(ctx, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(ctx, API, notify)?;
            dwrite(ctx, API, out, &notify.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    }
    dwrite(ctx, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(E_NOINTERFACE))
}

impl Carry<Dsound> for Watching {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dsound>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let answer = match self {
            Self::Events(handles) => handles.iter().all(|&handle| ctx.core().event(handle).is_some()),
            Self::Armed(target) => {
                scan(ctx, target)?;
                wake_service(ctx, target)?;
                true
            }
        };
        Ok(Carried::Now(answer, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("通知の登録はその場で進める"))
    }
}

/// 今の再生位置までに越えた通知を合図する。バッファの操作の境でも確かめ、
/// 時間で進む分は通知のスレッドが確かめる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(crate) fn scan(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    scan_mode(ctx, target, false, None)
}

/// 明示の Stop による一回分を確かめる。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(crate) fn scan_stop(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    scan_mode(ctx, target, true, None)
}

/// # 契約
/// - 前: 移動直前まで走査済み @caller
/// - 拒む: scan の拒むものなら `End`
/// - 後: 再生位置を先へ移すと越えた通知を合図する。戻すときは周回と数えない @test(exhaustive_notification_ranges)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32, u32, u32) -> Result<(), End>)]
pub(super) fn scan_seek(ctx: &mut Ctx<'_, '_, Dsound>, target: u32, from: u32, to: u32) -> Result<(), End> {
    scan_mode(ctx, target, false, Some((from, to)))
}

/// 毎回の経過時間を個別に丸めると、11025 Hz 等で走査のたびに端数を失う。
fn since_scan(buffer: &super::Buffer, now: kome::Instant) -> u64 {
    if !buffer.notify_was_playing {
        return 0;
    }
    let Some(play) = buffer.playing else { return 0 };
    clock::since(clock::Total(buffer.advanced(play, now)), clock::Total(buffer.advanced(play, buffer.notify_scan_time)))
}

/// 既にあれば通知のスレッドを起こす。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(crate) fn poke_service(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    let existing = {
        let Kind::Buffer(buffer) = super::api::dobject(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotifyTargetNotBuffer)) };
        buffer.notify_service
    };
    if let Some((_, wake)) = existing {
        ctx.raise_signal(wake)?;
    }
    Ok(())
}

const RETRIES: usize = 8;

/// 通知のスレッドを起こす。まだ無ければ作る。
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(), End>)]
pub(super) fn wake_service(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(), End> {
    let existing = {
        let Kind::Buffer(buffer) = super::api::dobject(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotifyTargetNotBuffer)) };
        buffer.notify_service
    };
    if existing.is_some() {
        return poke_service(ctx, target);
    }
    let (service, wake) = super::needs::spawn_notifier(ctx, target)?;
    ctx.dll_mut().services.insert(service, (target, wake));
    {
        let Kind::Buffer(buffer) = super::api::dobject_mut(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotifyTargetNotBuffer)) };
        buffer.notify_service = Some((service, wake));
    }
    ctx.raise_signal(wake)?;
    Ok(())
}

/// 次に通知を確かめる期限。
fn next_due(buffer: &super::Buffer, now: kome::Instant) -> Option<kome::Instant> {
    if !buffer.is_playing(now) || buffer.bytes.get() == 0 {
        return None;
    }
    let speed = buffer.bytes_per_second();
    if speed.0 == 0 {
        return None;
    }
    let current = buffer.notify_cursor;
    let looping = buffer.is_looping();
    // 通知を使わないゲームでも音を届ける。最後の断片はバッファの終端で渡す。
    let mut best = buffer.output.map(|_| {
        let tick = 10_000_000;
        let left = clock::Ring(buffer.bytes.get()).tail(buffer.position(now));
        if looping { tick } else { tick.min(speed.needs(u64::from(left)).0) }
    });
    for note in &buffer.notifications {
        let delta = if note.offset == STOP {
            if looping { continue; }
            clock::Ring(buffer.bytes.get()).tail(current)
        } else if let Some(delta) = cursor::distance(cursor::Scan { size: buffer.bytes.get(), from: current, looping }, note.offset) {
            delta
        } else {
            continue;
        };
        let nanos = speed.needs(u64::from(delta)).0;
        best = Some(best.map(|old| old.min(nanos)).absent(Absent::Unset, nanos));
    }
    best.and_then(|nanos| clock::Nanos(nanos).after(now.nanos())).map(kome::Instant::from_nanos)
}

/// 通知のスレッドの一回分: 越えた位置を合図し、次の期限か起こす印まで待つ。通知のスレッドでなければ `None`。
pub(super) fn service(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), thread: kome::ThreadId) -> Result<Option<Reply>, End> {
    let eip = sake::win::Windows::wave_service_gate();
    let mut ctx = enter::<Dsound>(loans, process, At { thread, eip })?;
    let Some(&served) = ctx.dll().services.get(&thread) else { return Ok(None) };
    serve_notify(&mut ctx, served).map(Some)
}

/// [`service`] の本体。文脈の位置は音の通知の入口で、`target` は通知するバッファ、`wake` は起こす印。
fn serve_notify(ctx: &mut Ctx<'_, '_, Dsound>, (target, wake): (u32, kome::ObjectId)) -> Result<Reply, End> {
    let thread = ctx.thread();
    // 解放した COM の番地を次のバッファが再利用しても、古いスレッドは引き継がない。
    if !matches!(ctx.dll().objects.get(&target).map(|object| &object.kind),
        Some(Kind::Buffer(buffer)) if buffer.notify_service == Some((thread, wake))) {
        ctx.dll_mut().services.remove(&thread);
        let process = ctx.process();
        ctx.env().kernel.release_object(process, wake)?;
        ctx.env().kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
        return Ok(Reply::Ended);
    }
    for _ in 0..RETRIES {
        super::playback::advance(ctx, target)?;
        scan(ctx, target)?;
        let now = ctx.now();
        let Kind::Buffer(buffer) = super::api::dobject(ctx, API, target)? else { return Err(unsupported(API, DsoundCase::NotifyTargetNotBuffer)) };
        let deadline = next_due(buffer, now).map(kome::Deadline::At).absent(Absent::Unset, kome::Deadline::Never);
        match sake::end::or_limit(ctx.env().kernel.wait(thread, &[wake], kome::WaitMode::Any, deadline, kome::Interruptible::No))? {
            Ok(kome::WaitStart::Blocked) => return Ok(Reply::Block(sake::win::Pending::Service)),
            Ok(kome::WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(sake::win::state("通知の待ちが何も無いのに解け続けた"))
}
