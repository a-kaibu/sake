//! 出力の終端の音量の変化の通知: 登録と解除、変化の知らせの並び、ホストの音の大きさ (Windows 実機 guest/wasapinotify.golden)。
//!
//! 知らせは別のスレッドが、登録の順に一つずつ [`IAudioEndpointVolumeCallback::OnNotify`] を呼んで届ける。

use kome::{Duration, Instant};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Slot};
use sake_winapi::portable::InterfaceAt;
use sake_winapi::step::{Halt, Operation, Step};

use super::endpoint::{Once, context_of, first, volume};
use super::services::answered;
use super::enumeration::done;
use super::pending::{Pending, operation, resumed};
use super::{E_INVALIDARG, Endpoints, S_OK, Wanting};
use crate::wasapi::audio::{Audio, Listener};
use crate::wasapi::endpoint::{CHANNELS, Volume, scalar_of};

/// 変えてから知らせるまでの時間。Windows は変えた方法が戻った後に別のスレッドで呼ぶ (guest/wasapinotify.golden)。
pub const DELIVERY: Duration = Duration::from_nanos(1_000_000);
/// IAudioEndpointVolumeCallback::OnNotify の位置。
const ON_NOTIFY: Slot = Slot(3);

/// 一つの知らせ: 呼ぶ相手と AUDIO_VOLUME_NOTIFICATION_DATA の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Notification {
    /// 呼ぶ相手。
    pub listener: InterfaceAt,
    /// 中身。
    pub data: Vec<u8>,
    /// 呼ぶ時刻。
    pub due: Instant,
}

/// AUDIO_VOLUME_NOTIFICATION_DATA の中身。
///
/// # 契約
/// - 後: 文脈、消音、全体の段の値、チャンネルの数、チャンネルの段の値の順 @test(a_notification_carries_the_volume)
#[must_use]
pub fn data(context: [u8; 16], volume: Volume) -> Vec<u8> {
    let channels = [0, 1].map(|channel| volume.channel(channel).map(|decibels| scalar_of(decibels).to_bits()).absent(Absent::NotFound, 0));
    let words = [volume.muted(), scalar_of(volume.master()).to_bits(), u32::from(CHANNELS)];
    context.into_iter().chain(words.into_iter().chain(channels).flat_map(u32::to_le_bytes)).collect()
}

/// `notification` を届ける呼び出し。
///
/// # 契約
/// - 後: 相手の OnNotify を中身を指す引数で呼ぶ @test(a_notification_calls_on_notify)
///
/// # Errors
///
/// 相手の仮想関数の表を読めなければ access violation。
pub fn delivery(guest: &mut Guest<'_>, Notification { listener, data, .. }: Notification) -> Result<Invoke, Halt> {
    Invoke::method(guest, (ComObject(listener.at().get()), listener.width()), ON_NOTIFY, vec![Argument::Block(data)])
}

/// `after` を音量にして、ホストへ大きさを伝え、登録があれば知らせを並べる。`code` を答える。
pub(super) fn announced(mut state: Endpoints<'_>, after: Volume, context: Va, code: u32) -> Result<Step<Wanting, Pending>, Halt> {
    let context = context_of(&mut state, context)?;
    let now = state.now;
    let speaker = &mut state.audio.speaker;
    speaker.volume = after;
    let data = data(context, after);
    let due = now.checked_add(DELIVERY).absent(Absent::OutOfRange, Instant::from_nanos(u64::MAX));
    let notices: Vec<Notification> = speaker.listeners.iter().map(|held| Notification { listener: held.listener, data: data.clone(), due }).collect();
    speaker.pending.extend(notices);
    Ok(Step::Ask(Wanting::Loudness(after.gains().map(f32::to_bits)), Pending::Loudened { code }))
}

/// ホストへ大きさを伝えた後: 知らせるスレッドがあれば起こす。
pub(super) fn loudened(state: &Endpoints<'_>, code: u32) -> Step<Wanting, Pending> {
    match state.audio.speaker.notifier.filter(|_| !state.audio.speaker.pending.is_empty()) {
        Some(notifier) => Step::Ask(Wanting::Wake(notifier.wake), Pending::Announced { code }),
        None => done(code),
    }
}

operation!(
    /// IAudioEndpointVolume::RegisterControlChangeNotify。
    RegisterControlChangeNotify, (ComObject, InterfaceAt), register
);
operation!(
    /// IAudioEndpointVolume::UnregisterControlChangeNotify。
    UnregisterControlChangeNotify, (ComObject, InterfaceAt), unregister
);

/// 相手の AddRef か Release。
pub(super) fn counted(guest: &mut Guest<'_>, listener: InterfaceAt, slot: Slot) -> Result<Wanting, Halt> {
    Ok(Wanting::Call(Invoke::method(guest, (ComObject(listener.at().get()), listener.width()), slot, Vec::new())?))
}

fn register(mut state: Endpoints<'_>, (this, listener): (ComObject, InterfaceAt)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    let clears = first(&mut state, Once::Listen);
    if listener.at().get() == 0 {
        return Ok(answered(E_INVALIDARG, clears));
    }
    let call = counted(&mut state.guest, listener, Slot::ADD_REF)?;
    Ok(Step::Ask(call, Pending::Listened { object: this.0, listener, clears }))
}

/// AddRef の後: 登録して、知らせるスレッドが無ければ作る。
pub(super) fn listened(state: Endpoints<'_>, held: Listener, clears: bool) -> Step<Wanting, Pending> {
    let speaker = &mut state.audio.speaker;
    speaker.listeners.push(held);
    if speaker.notifier.is_some() {
        return answered(S_OK, clears);
    }
    Step::Ask(Wanting::Notifier, Pending::Notifying { clears })
}

fn unregister(mut state: Endpoints<'_>, (this, listener): (ComObject, InterfaceAt)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    if listener.at().get() == 0 {
        return Ok(done(E_INVALIDARG));
    }
    let removed = withdraw(state.audio, |held| held.object == this.0 && held.listener.at() == listener.at());
    released(&mut state, removed)
}

/// `gone` に当てはまる登録と、その相手への届いていない知らせを外して、外した相手を返す。
pub(super) fn withdraw(audio: &mut Audio, gone: impl Fn(&Listener) -> bool) -> Vec<InterfaceAt> {
    let speaker = &mut audio.speaker;
    let mut removed = Vec::new();
    let mut kept = Vec::new();
    for held in &speaker.listeners {
        if gone(held) {
            removed.push(held.listener);
        } else {
            kept.push(*held);
        }
    }
    speaker.pending.retain(|notice| kept.iter().any(|held| held.listener == notice.listener));
    speaker.listeners = kept;
    removed
}

/// 相手を一つずつ Release する。
pub(super) fn released(state: &mut Endpoints<'_>, mut left: Vec<InterfaceAt>) -> Result<Step<Wanting, Pending>, Halt> {
    let Some(listener) = left.pop() else { return Ok(done(S_OK)) };
    let call = counted(&mut state.guest, listener, Slot::RELEASE)?;
    Ok(Step::Ask(call, Pending::Unlistened { left }))
}

#[cfg(test)]
mod tests;
