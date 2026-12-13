//! IDirectSoundNotify — 位置と停止の通知。

use super::api::{DSERR_INVALIDCALL, DS_OK, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDNOTIFY, IID_IUNKNOWN, dobject, dnew_object, dread, dretain, dwrite};
use super::{Kind, Notification};
use crate::end::End;
use crate::win::api::{At, unsupported};
use crate::win::handles::{Handle, Object};
use crate::win::{Env, Reply, Windows};

const API: &str = "IDirectSoundNotify";
const STOP: u32 = 0xffff_ffff;

/// Notify のオブジェクトから通知対象のバッファへ辿る。
///
/// # 契約
/// - 前: なし
/// - 拒む: Notify でなければ `End`
/// - 後: 通知対象のバッファのオブジェクトの番地
/// - 失敗: 何も変えない
fn notify_buffer(win: &Windows, this: u32) -> Result<u32, End> {
    match dobject(win, API, this)? {
        Kind::Notify { buffer } => Ok(*buffer),
        Kind::NotifyUnknown { notify } => match dobject(win, API, *notify)? {
            Kind::Notify { buffer } => Ok(*buffer),
            Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::NotifyUnknown { .. } => Err(unsupported(API, "Notify でない facade の本体")),
        },
        Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } => Err(unsupported(API, "Notify でないオブジェクト")),
    }
}

/// QueryInterface — 実機: 自身は同じポインタ、IUnknown は別の facade。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない IID・書けない出力先なら `End`
/// - 後: IID_IDirectSoundNotify は本体、IID_IUnknown は facade、他は NULL と E_NOINTERFACE @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 参照や facade を作るか書く途中で止まる
pub(super) fn query_interface_notify(win: &mut Windows, env: &mut Env<'_>, at: At, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted = match dread(win, env, at, API, iid, 16)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if matches!(dobject(win, API, this)?, Kind::Notify { .. }) {
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(win, API, this)?;
            if !dwrite(win, env, API, out, &this.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IUNKNOWN {
            let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUNDNOTIFY_UNKNOWN, Kind::NotifyUnknown { notify: this })?;
            if !dwrite(win, env, API, out, &addr.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            return Ok(Reply::Return(DS_OK));
        }
    } else if let Kind::NotifyUnknown { notify } = dobject(win, API, this)? {
        let notify = *notify;
        if wanted == IID_IUNKNOWN {
            dretain(win, API, this)?;
            if !dwrite(win, env, API, out, &this.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(win, API, notify)?;
            if !dwrite(win, env, API, out, &notify.to_le_bytes())? {
                return Ok(Reply::Return(E_INVALIDARG));
            }
            return Ok(Reply::Return(DS_OK));
        }
    }
    if !dwrite(win, env, API, out, &0u32.to_le_bytes())? {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(E_NOINTERFACE))
}

/// 通知の走査の起点を今の状態へ戻す。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 位置・速度・再生の状態を今のバッファから写す
/// - 変える: buffer
fn reset_tracking(buffer: &mut super::Buffer, now: kome::Instant) {
    buffer.notify_cursor = buffer.position(now);
    buffer.notify_total = u64::from(buffer.notify_cursor);
    buffer.notify_scan_time = now;
    buffer.notify_was_playing = buffer.is_playing(now);
    buffer.notify_looping = buffer.is_looping();
}

/// SetNotificationPositions — 実機の検査 (dsound.golden の snp-*)。
///
/// # 契約
/// - 前: なし
/// - 拒む: Notify でない、読めない位置の列なら `End`
/// - 後: count 0 は通知を消す。positions NULL、範囲外か重複する位置、NULL/不正なイベントは E_INVALIDARG。正しければ通知を覚える @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むか、覚えた後で合図する途中で止まる
pub(super) fn set_notification_positions(win: &mut Windows, env: &mut Env<'_>, at: At, [this, count, positions]: [u32; 3]) -> Result<Reply, End> {
    let target = notify_buffer(win, this)?;
    let now = env.kernel.now();
    let playing = {
        let Kind::Buffer(buffer) = super::api::dobject(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.is_playing(now)
    };
    if playing {
        return Ok(Reply::Return(DSERR_INVALIDCALL));
    }
    if count == 0 {
        let now = env.kernel.now();
        let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.notifications.clear();
        reset_tracking(buffer, now);
        return Ok(Reply::Return(DS_OK));
    }
    if positions == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let len = count.checked_mul(8).ok_or(unsupported(API, "大きすぎる通知の列"))?;
    let bytes = match dread(win, env, at, API, positions, len)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let Kind::Buffer(buffer) = super::api::dobject(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
    let size = buffer.bytes;
    let mut found = Vec::new();
    for index in 0..usize::try_from(count).unwrap_or(0) {
        let at = index.saturating_mul(8);
        let offset = super::api::u32_at(&bytes, at);
        let event = super::api::u32_at(&bytes, at.saturating_add(4));
        let valid_offset = offset == STOP || offset < size;
        let valid_event = event != 0 && matches!(win.handles.get(Handle(event)), Some(Object::Event(_)));
        if !valid_offset || !valid_event || found.iter().any(|entry: &Notification| entry.offset == offset) {
            return Ok(Reply::Return(E_INVALIDARG));
        }

        found.push(Notification { offset, event });
    }
    let now = env.kernel.now();
    let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
    buffer.notifications = found;
    reset_tracking(buffer, now);
    scan(win, env, target)?;
    wake_service(win, env, target)?;
    Ok(Reply::Return(DS_OK))
}

/// 今の再生位置までに越えた通知を合図する。バッファの操作の境でも確かめ、
/// 時間で進む分は通知のスレッドが確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: バッファでない、kome の合図に失敗するなら `End`
/// - 後: 前回の位置から今の位置までに越えた位置のイベントを合図する。自然な終了では STOP を合図しない
/// - 変える: env, win
/// - 失敗: 変えうる env — 合図の途中で止まる
pub(crate) fn scan(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    scan_mode(win, env, target, false, None)
}

/// 明示の Stop による一回分を確かめる。
///
/// # 契約
/// - 前: Stop の入口では再生していた @caller
/// - 拒む: scan の拒むものなら `End`
/// - 後: scan と同じで、STOP の通知も合図する
/// - 変える: env, win
/// - 失敗: 変えうる env — 合図の途中で止まる
pub(crate) fn scan_stop(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    scan_mode(win, env, target, true, None)
}

/// # 契約
/// - 前: 移動直前まで走査済み @caller
/// - 拒む: scan の拒むものなら `End`
/// - 後: 再生位置を先へ移すと越えた通知を合図する。戻すときは周回と数えない @test(exhaustive_notification_ranges)
/// - 変える: env, win
/// - 失敗: 変えうる env — 合図の途中で止まる
pub(super) fn scan_seek(win: &mut Windows, env: &mut Env<'_>, target: u32, from: u32, to: u32) -> Result<(), End> {
    scan_mode(win, env, target, false, Some((from, to)))
}

/// 現在地は含めず、次に通知位置を踏むまでの距離。期限と通過判定に共通。
///
/// # 契約
/// - 前: offset は停止通知以外の有効な位置、from は終端以下 @caller
/// - 拒む: 周回せず既に通過した位置なら None
/// - 後: 同じ位置は一周後。全長と位置を先に足さず 32 ビットに収める @test(exhaustive_notification_ranges)
pub(super) fn distance(size: u32, from: u32, offset: u32, looping: bool) -> Option<u32> {
    let start = if looping && from == size { 0 } else { from };
    if offset > start {
        Some(offset.saturating_sub(start))
    } else if looping {
        Some(size.saturating_sub(start).saturating_add(offset))
    } else {
        None
    }
}

/// 時計なら周回数を保つ。位置の指定なら、過去の周回数を捨てて移動の両端を同じ周に置く。
///
/// # 契約
/// - 前: なし
/// - 後: (走査の起点、更新後の累計、前進距離)。後ろへ戻すときの前進距離は 0 @test(exhaustive_notification_ranges)
pub(super) fn travel(cursor: u32, total: u64, advanced: u64, seek: Option<(u32, u32)>) -> (u32, u64, u64) {
    match seek {
        Some((from, to)) => (from, u64::from(to), u64::from(to.saturating_sub(from))),
        None => (cursor, total.saturating_add(advanced), advanced),
    }
}

/// 毎回の経過時間を個別に丸めると、11025 Hz 等で走査のたびに端数を失う。
///
/// # 契約
/// - 前: 再生の起点を変える前に走査する
/// - 後: 同じ起点から計算した累計の差。前回停止中か再生の起点がなければ 0
fn since_scan(buffer: &super::Buffer, now: kome::Instant) -> u64 {
    if !buffer.notify_was_playing {
        return 0;
    }
    let Some(play) = buffer.playing else { return 0 };
    buffer.advanced(play, now).saturating_sub(buffer.advanced(play, buffer.notify_scan_time))
}

/// 通知の走査の本体。
///
/// # 契約
/// - 前: `stop_fires` は明示の Stop で再生が終わるときだけ真 @caller
/// - 拒む: バッファでない、kome の合図に失敗するなら `End`
/// - 後: 越えた通知を合図する。`stop_fires` なら STOP も合図する
/// - 変える: env, win
/// - 失敗: 変えうる env — 合図の途中で止まる
fn scan_mode(win: &mut Windows, env: &mut Env<'_>, target: u32, stop_fires: bool, seek: Option<(u32, u32)>) -> Result<(), End> {
    let now = env.kernel.now();
    let mut fire = Vec::new();
    {
        let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        let playing = buffer.is_playing(now);
        let looping = buffer.is_looping();
        let interval_looping = if playing { looping } else { buffer.notify_looping };
        let interval_playing = playing || buffer.notify_was_playing;
        let starting = playing && !buffer.notify_was_playing;
        let advanced = since_scan(buffer, now);
        let (previous, mut total, forward) = travel(buffer.notify_cursor, buffer.notify_total, advanced, seek);
        if interval_playing && !interval_looping {
            total = total.min(u64::from(buffer.bytes));
        }
        let current = super::cursor(buffer.bytes, total, interval_looping);
        for note in &buffer.notifications {
            if note.offset == STOP {
                if stop_fires && !playing {
                    fire.push(note.event);
                }
                continue;
            }
            let crossed = distance(buffer.bytes, previous, note.offset, interval_looping).is_some_and(|at| u64::from(at) <= forward);
            if interval_playing && (crossed || (starting && note.offset == current)) {
                fire.push(note.event);
            }
        }
        buffer.notify_cursor = current;
        buffer.notify_total = total;
        buffer.notify_scan_time = now;
        buffer.notify_was_playing = playing;
        buffer.notify_looping = looping;
    }
    for handle in fire {
        if let Some(Object::Event(object)) = win.handles.get(Handle(handle)) {
            env.kernel.signal(win.process, object, kome::SignalOp::Set(1))?;
        }
    }
    Ok(())
}

/// 既にあれば通知のスレッドを起こす。
///
/// # 契約
/// - 前: なし
/// - 拒む: バッファでないか kome の失敗なら `End`
/// - 後: 通知のスレッドがあれば起こす印を立てる。無ければ何もしない
/// - 変える: env
/// - 失敗: 変えうる env — 合図の途中で止まる
pub(crate) fn poke_service(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    let existing = {
        let Kind::Buffer(buffer) = super::api::dobject(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.notify_service
    };
    if let Some((_, wake)) = existing {
        env.kernel.signal(win.process, wake, kome::SignalOp::Set(1))?;
    }
    Ok(())
}

const SERVICE_STACK: u32 = 0x1_0000;
const RETRIES: usize = 8;

/// 通知のスレッドを起こす。まだ無ければ作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: バッファでない、資源が尽きる、スレッドを作れないなら `End`
/// - 後: 通知のスレッドがあり、起こす印が立つ
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 資源かスレッドを作る途中で止まる
pub(super) fn wake_service(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    let existing = {
        let Kind::Buffer(buffer) = super::api::dobject(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.notify_service
    };
    if existing.is_some() {
        return poke_service(win, env, target);
    }
    let wake = crate::end::or_limit(env.kernel.create_object(win.process, kome::SignalSpec::new(kome::SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    let gate = win.wave_service_gate();
    let id = win.spawn(env, crate::guest::Va::new(gate), target, SERVICE_STACK, crate::win::TlsReason::ThreadAttach, kome::Start::Ready)?.map_err(End::Limit)?;
    let service = win.records.thread(id).ok_or(crate::win::state("通知のスレッドが無い"))?;
    win.dsound.services.insert(service, (target, wake));
    {
        let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.notify_service = Some((service, wake));
    }
    env.kernel.signal(win.process, wake, kome::SignalOp::Set(1))?;
    Ok(())
}

/// バイト数を鳴らすナノ秒 (切り上げ)。
///
/// # 契約
/// - 前: `bytes_per_second` は 0 でない
/// - 拒む: 失敗しない
/// - 後: `bytes` を `bytes_per_second` で鳴らすナノ秒
fn nanos_for(bytes: u64, bytes_per_second: u64) -> u64 {
    let nanos = u128::from(bytes).saturating_mul(1_000_000_000).div_ceil(u128::from(bytes_per_second));
    u64::try_from(nanos).unwrap_or(u64::MAX)
}

/// 次に通知を確かめる期限。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 次の位置通知、停止通知、音の出力期限のうち最初の時刻。無ければ `None`
fn next_due(buffer: &super::Buffer, now: kome::Instant) -> Option<kome::Instant> {
    if !buffer.is_playing(now) || buffer.bytes == 0 {
        return None;
    }
    let speed = buffer.bytes_per_second();
    if speed == 0 {
        return None;
    }
    let current = buffer.notify_cursor;
    let looping = buffer.is_looping();
    // 通知を使わないゲームでも音を届ける。最後の断片はバッファの終端で渡す。
    let mut best = buffer.output.map(|_| {
        let tick = 10_000_000;
        let left = buffer.bytes.saturating_sub(buffer.position(now));
        if looping { tick } else { tick.min(nanos_for(u64::from(left), speed)) }
    });
    for note in &buffer.notifications {
        let delta = if note.offset == STOP {
            if looping { continue; }
            buffer.bytes.saturating_sub(current)
        } else if let Some(delta) = distance(buffer.bytes, current, note.offset, looping) {
            delta
        } else {
            continue;
        };
        let nanos = nanos_for(u64::from(delta), speed);
        best = Some(best.map_or(nanos, |old| old.min(nanos)));
    }
    best.and_then(|nanos| now.checked_add(kome::Duration::from_nanos(nanos)))
}

/// 通知のスレッドの一回分: 越えた位置を合図し、次の期限か起こす印まで待つ。
///
/// # 契約
/// - 前: なし
/// - 拒む: スレッドに対応するバッファが無いか、scan の拒むものなら `End`
/// - 後: 越えた通知を合図し、次の期限か起こす印まで待つ。バッファが無ければスレッドを終える
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 合図した後で止まる
pub(crate) fn service(win: &mut Windows, env: &mut Env<'_>, thread: kome::ThreadId) -> Result<Reply, End> {
    let Some(&(target, wake)) = win.dsound.services.get(&thread) else {
        env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
        return Ok(Reply::Ended);
    };
    // 解放した COM の番地を次のバッファが再利用しても、古いスレッドは引き継がない。
    if !matches!(win.dsound.objects.get(&target).map(|object| &object.kind),
        Some(Kind::Buffer(buffer)) if buffer.notify_service == Some((thread, wake))) {
        win.dsound.services.remove(&thread);
        env.kernel.release_object(win.process, wake)?;
        env.kernel.terminate_thread(thread, kome::ExitCode::new(0))?;
        return Ok(Reply::Ended);
    }
    for _ in 0..RETRIES {
        super::playback::advance(win, env, target)?;
        scan(win, env, target)?;
        let now = env.kernel.now();
        let Kind::Buffer(buffer) = super::api::dobject(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        let deadline = next_due(buffer, now).map_or(kome::Deadline::Never, kome::Deadline::At);
        match crate::end::or_limit(env.kernel.wait(thread, &[wake], kome::WaitMode::Any, deadline, kome::Interruptible::No))? {
            Ok(kome::WaitStart::Blocked) => return Ok(Reply::Block(crate::win::Pending::Wave)),
            Ok(kome::WaitStart::Done(_)) => {}
            Err(resource) => return Err(End::Limit(resource)),
        }
    }
    Err(crate::win::state("通知の待ちが何も無いのに解け続けた"))
}
