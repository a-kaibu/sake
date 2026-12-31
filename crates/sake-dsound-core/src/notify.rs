//! IDirectSoundNotify の通知の位置の登録 — 実機の規則は guest/dsound.golden の snp-*。

use kome::Instant;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::portable::DsNotifiesAt;
use sake_winapi::word::Word;
use sake_core::end::Broken;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::buffer::Buffers;
use crate::cases::DsoundCase;
use crate::clock;
use crate::object::{Kind, Object};
use crate::result::{DS_OK, DSERR_INVALIDCALL, E_INVALIDARG};
use crate::state::{Buffer, Notification};

#[cfg(test)]
mod tests;

/// 停止を知らせる位置。
pub const STOP: u32 = 0xffff_ffff;

/// 通知の位置の登録がホストに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Watching {
    /// どのハンドルもイベントか。
    Events(Vec<u32>),
    /// 番地のバッファの通知を覚えた: 今の位置までを合図し、通知のスレッドを起こす。
    Armed(u32),
}

impl Ask for Watching {
    /// `Events` はどれもイベントか、`Armed` はいつも真。
    type Reply = bool;
}

/// 頼みの後の一手。
#[derive(Clone, Debug, Save)]
pub enum Registering {
    /// イベントを確かめる。
    Checking {
        /// バッファ。
        target: u32,
        /// 覚える通知。
        notes: Vec<Notification>,
    },
    /// 通知のスレッドを起こした。
    Done,
}

/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// `this` の通知のオブジェクトが知らせるバッファの番地。IUnknown の facade なら本体に辿る。
///
/// # Errors
///
/// 通知のオブジェクトでなければ拒む。
///
/// # 契約
/// - 後: 本体も facade も同じバッファ @test(prop_both_faces_of_a_notify_name_the_buffer)
pub fn notified(objects: &BTreeMap<u32, Object>, this: u32) -> Result<u32, Halt> {
    let kind = |at: u32| objects.get(&at).map(|object| &object.kind).ok_or(refused(DsoundCase::NotDirectSoundObject));
    match kind(this)? {
        Kind::Notify { buffer } => Ok(*buffer),
        Kind::NotifyUnknown { notify } => match kind(*notify)? {
            Kind::Notify { buffer } => Ok(*buffer),
            Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::NotifyUnknown { .. } => Err(refused(DsoundCase::NotifyFacadeBody)),
        },
        Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } => Err(refused(DsoundCase::NotNotify)),
    }
}

/// 通知の対象のバッファ。
///
/// # Errors
///
/// バッファでなければ拒む。
fn target_buffer(objects: &mut BTreeMap<u32, Object>, target: u32) -> Result<&mut Buffer, Halt> {
    match objects.get_mut(&target).map(|object| &mut object.kind) {
        Some(Kind::Buffer(buffer)) => Ok(buffer),
        Some(Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) => Err(refused(DsoundCase::NotifyTargetNotBuffer)),
        None => Err(refused(DsoundCase::NotDirectSoundObject)),
    }
}

/// 通知の走査の起点を今の状態へ戻す。
fn reset_tracking(buffer: &mut Buffer, now: Instant) {
    buffer.notify_cursor = buffer.position(now);
    buffer.notify_total = u64::from(buffer.notify_cursor);
    buffer.notify_scan_time = now;
    buffer.notify_was_playing = buffer.is_playing(now);
    buffer.notify_looping = buffer.is_looping();
}

/// 番地の幅の DSBPOSITIONNOTIFY の一組の大きさと、hEventNotify の場所。
const fn entry_of(width: Word) -> (usize, usize) {
    match width {
        Word::Narrow => (8, 4),
        Word::Wide => (16, 8),
    }
}

/// `entry` の `at` からの 32 ビット。
fn word_at(entry: &[u8], at: usize) -> Result<u32, Halt> {
    let word = entry.get(at..).and_then(<[u8]>::first_chunk::<4>).ok_or(Halt::Broken(Broken::State("通知の一組が短い")))?;
    Ok(u32::from_le_bytes(*word))
}

/// `SetNotificationPositions` — 鳴っていないバッファの通知の位置を置き換える。
///
/// # 契約
/// - 拒む: 通知のオブジェクトでない、読めない位置の列なら `Halt` @test(prop_both_faces_of_a_notify_name_the_buffer)
/// - 後: count 0 は通知を消す。鳴っていれば DSERR_INVALIDCALL。positions NULL、範囲外か重複する位置、イベントでないハンドルは E_INVALIDARG。正しければ通知を覚える @test(prop_positions_inside_the_buffer_are_kept) @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
pub struct SetNotificationPositions;

impl Operation for SetNotificationPositions {
    type Args = (ComObject, DataLength, DsNotifiesAt);
    type State<'a> = Buffers<'a>;
    type Ask = Watching;
    type Next = Registering;

    fn start(mut view: Buffers<'_>, (this, count, positions): Self::Args) -> Result<Step<Watching, Registering>, Halt> {
        let target = notified(view.objects, this.0)?;
        let now = view.now;
        let buffer = target_buffer(view.objects, target)?;
        if buffer.is_playing(now) {
            return Ok(Step::Done(Answer::new(DSERR_INVALIDCALL)));
        }
        if count.0 == 0 {
            buffer.notifications.clear();
            reset_tracking(buffer, now);
            return Ok(Step::Done(Answer::new(DS_OK)));
        }
        if positions.at().get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let size = buffer.bytes.get();
        let len = clock::notes_len(count.0).ok_or(refused(DsoundCase::TooManyNotifications))?;
        let len = usize::try_from(len).map_err(|_wide| refused(DsoundCase::TooManyNotifications))?;
        let (stride, event_at) = entry_of(positions.width());
        let len = len.checked_mul(stride / 8).ok_or(refused(DsoundCase::TooManyNotifications))?;
        let bytes = refuse_fault(view.guest.read_vec(positions.at(), len), DsoundCase::UnreadableArgs)?;
        let mut notes: Vec<Notification> = Vec::new();
        for entry in bytes.chunks_exact(stride) {
            let offset = word_at(entry, 0)?;
            let event = word_at(entry, event_at)?;
            let inside = offset == STOP || offset < size;
            if !inside || event == 0 || notes.iter().any(|note| note.offset == offset) {
                return Ok(Step::Done(Answer::new(E_INVALIDARG)));
            }
            notes.push(Notification { offset, event });
        }
        let events = notes.iter().map(|note| note.event).collect();
        Ok(Step::Ask(Watching::Events(events), Registering::Checking { target, notes }))
    }

    fn resume(view: Buffers<'_>, next: Registering, events: bool) -> Result<Step<Watching, Registering>, Halt> {
        let Registering::Checking { target, notes } = next else { return Ok(Step::Done(Answer::new(DS_OK))) };
        if !events {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let now = view.now;
        let buffer = target_buffer(view.objects, target)?;
        buffer.notifications = notes;
        reset_tracking(buffer, now);
        Ok(Step::Ask(Watching::Armed(target), Registering::Done))
    }
}
