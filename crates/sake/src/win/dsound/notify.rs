//! IDirectSoundNotify — 位置と停止の通知。

use super::api::{DS_OK, E_INVALIDARG, E_NOINTERFACE, IID_IDIRECTSOUNDNOTIFY, IID_IUNKNOWN, dobject, dnew_object, dread, dretain, dwrite};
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
pub(super) fn query_interface_notify(win: &mut Windows, env: &mut Env<'_>, this: u32, iid: u32, out: u32) -> Result<Reply, End> {
    let wanted = dread(win, env, API, iid, 16)?;
    if matches!(dobject(win, API, this)?, Kind::Notify { .. }) {
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(win, API, this)?;
            dwrite(win, env, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IUNKNOWN {
            let addr = dnew_object(win, env, &super::vtables::IDIRECTSOUNDNOTIFY_UNKNOWN, Kind::NotifyUnknown { notify: this })?;
            dwrite(win, env, API, out, &addr.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    } else if let Kind::NotifyUnknown { notify } = dobject(win, API, this)? {
        let notify = *notify;
        if wanted == IID_IUNKNOWN {
            dretain(win, API, this)?;
            dwrite(win, env, API, out, &this.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
        if wanted == IID_IDIRECTSOUNDNOTIFY {
            dretain(win, API, notify)?;
            dwrite(win, env, API, out, &notify.to_le_bytes())?;
            return Ok(Reply::Return(DS_OK));
        }
    }
    dwrite(win, env, API, out, &0u32.to_le_bytes())?;
    Ok(Reply::Return(E_NOINTERFACE))
}

/// SetNotificationPositions — 実機の検査 (dsound.golden の snp-*)。
///
/// # 契約
/// - 前: なし
/// - 拒む: Notify でない、読めない位置の列なら `End`
/// - 後: count 0 は通知を消す。positions NULL、範囲外か重複する位置、NULL/不正なイベントは E_INVALIDARG。正しければ通知を覚える @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むか、覚えた後で合図する途中で止まる
pub(super) fn set_notification_positions(win: &mut Windows, env: &mut Env<'_>, _: At, [this, count, positions]: [u32; 3]) -> Result<Reply, End> {
    let target = notify_buffer(win, this)?;
    if count == 0 {
        let now = env.kernel.now();
        let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        buffer.notifications.clear();
        buffer.notify_cursor = buffer.position(now);
        buffer.notify_was_playing = buffer.is_playing(now);
        return Ok(Reply::Return(DS_OK));
    }
    if positions == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let len = count.checked_mul(8).ok_or(unsupported(API, "大きすぎる通知の列"))?;
    let bytes = dread(win, env, API, positions, len)?;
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
    buffer.notify_cursor = buffer.position(now);
    buffer.notify_was_playing = buffer.is_playing(now);
    scan(win, env, target)?;
    Ok(Reply::Return(DS_OK))
}

/// 今の再生位置までに越えた通知を合図する。非同期の通知スレッドはまだ無いので、
/// バッファの操作の境で確かめる。
///
/// # 契約
/// - 前: なし
/// - 拒む: バッファでない、kome の合図に失敗するなら `End`
/// - 後: 前回の位置から今の位置までに越えた位置のイベントを合図し、再生から停止へ移っていれば STOP を合図する
/// - 変える: env, win
/// - 失敗: 変えうる env — 合図の途中で止まる
pub(crate) fn scan(win: &mut Windows, env: &mut Env<'_>, target: u32) -> Result<(), End> {
    let now = env.kernel.now();
    let mut fire = Vec::new();
    {
        let Kind::Buffer(buffer) = super::api::dobject_mut(win, API, target)? else { return Err(unsupported(API, "バッファでない通知対象")) };
        let current = buffer.position(now);
        let playing = buffer.is_playing(now);
        let previous = buffer.notify_cursor;
        let looping = matches!(buffer.playing, Some(play) if play.looping);
        for note in &buffer.notifications {
            if note.offset == STOP {
                if buffer.notify_was_playing && !playing {
                    fire.push(note.event);
                }
                continue;
            }
            let crossed = if playing && looping && buffer.bytes != 0 {
                let size = buffer.bytes;
                let elapsed = current.wrapping_add(size).wrapping_sub(previous).checked_rem(size).unwrap_or(0);
                let at = note.offset.wrapping_add(size).wrapping_sub(previous).checked_rem(size).unwrap_or(0);
                elapsed != 0 && at <= elapsed
            } else {
                previous < note.offset && note.offset <= current
            };
            if playing && crossed {
                fire.push(note.event);
            }
        }
        buffer.notify_cursor = current;
        buffer.notify_was_playing = playing;
    }
    for handle in fire {
        if let Some(Object::Event(object)) = win.handles.get(Handle(handle)) {
            env.kernel.signal(win.process, object, kome::SignalOp::Set(1))?;
        }
    }
    Ok(())
}
