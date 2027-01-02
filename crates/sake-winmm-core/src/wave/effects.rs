//! 装置を今まで進めて、ホストとカーネルへ知らせることを並べる。

use smallvec::SmallVec;
use kome::{Instant, ObjectId};
use sake_num::host_len;
use sake_winapi::args::{Handle, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Ask, Halt, refuse_fault};

use super::cases::WaveCase;
use super::headers::mark_returned;
use super::open::Notify;
use super::opened::Wave;
use super::queue::Settled;

/// 返ったバッファの通知 (MM_WOM_DONE と WOM_DONE は同じ番号)。
pub const WOM_DONE: u32 = 0x3BD;
/// 装置を閉じた通知 (MM_WOM_CLOSE と WOM_CLOSE は同じ番号)。
pub const WOM_CLOSE: u32 = 0x3BC;

/// 届ける通知。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// メッセージ。
    pub message: u32,
    /// HWAVEOUT。
    pub handle: u32,
    /// param1 (返った WAVEHDR か 0)。
    pub param: u32,
}

/// [`Effect`] の並び。一つの関数が起こすのはほとんどが二つまで。
pub type Effects = SmallVec<[Effect; 2]>;

/// 関数の外で起こすこと。並びの順に起こす。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 鳴らす音をホストへ渡す。
    Play {
        /// HWAVEOUT。
        stream: u32,
        /// 鳴り始める時刻。
        at: Instant,
        /// PCM のバイト。
        bytes: Vec<u8>,
    },
    /// 音の流れを閉じる。
    Close {
        /// HWAVEOUT。
        stream: u32,
    },
    /// 通知のスレッドを起こす。
    Wake(ObjectId),
    /// イベントを立てる。
    Event(Handle),
    /// スレッドの列へ投函する。
    Thread(u32, Notice),
    /// ウィンドウの列へ投函する。
    Window(Hwnd, Notice),
}

/// 処理が関数の外へ頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 並びの順に起こす。
    Effects(Effects),
    /// ゲストの通知の手続きを呼ぶ。
    Call(Invoke),
}

impl Ask for Asked {
    type Reply = ();
}

/// イベントとウィンドウとスレッドへの通知 (手続きの通知と通知しない指定は `None`)。
///
/// # 契約
/// - 後: 通知の仕方に合う一つの起こすこと @test(prop_each_notify_has_its_effect)
#[must_use]
pub const fn deliver(notify: Notify, notice: Notice) -> Option<Effect> {
    match notify {
        Notify::Nothing | Notify::Function { .. } => None,
        Notify::Event(event) => Some(Effect::Event(event)),
        Notify::Thread(number) => Some(Effect::Thread(number, notice)),
        Notify::Window(window) => Some(Effect::Window(window, notice)),
    }
}

/// 通知の手続きの呼び出し (`proc(hwo, uMsg, dwInstance, dwParam1, dwParam2)`)。手続きへの通知でなければ `None`。
///
/// # 契約
/// - 後: 通知の順の 5 個の引数で手続きを呼ぶ @test(prop_the_callback_takes_the_notice)
#[must_use]
pub fn callback(notify: Notify, notice: Notice) -> Option<Invoke> {
    match notify {
        Notify::Function { proc_addr, instance } => {
            let args = arguments(notice, instance);
            Some(Invoke { target: proc_addr, args })
        }
        Notify::Nothing | Notify::Event(_) | Notify::Window(_) | Notify::Thread(_) => None,
    }
}

/// 通知の手続き (`proc(hwo, uMsg, dwInstance, dwParam1, dwParam2)`) の引数。dwInstance は番地の幅。
#[must_use]
pub fn arguments(notice: Notice, instance: u64) -> Vec<Argument> {
    let [handle, message, param, zero] = [notice.handle, notice.message, notice.param, 0].map(Argument::Value);
    vec![handle, message, Argument::LongPtr(instance), param, zero]
}

/// 返ったバッファ `header` の通知: 手続きの通知は通知のスレッドの列へ積んで起こし、他は届けることを並べる。
pub(super) fn notify_done(wave: &mut Wave, handle: Handle, header: u32, effects: &mut Effects) {
    if let Notify::Function { .. } = wave.notify {
        wave.calls.push_back((WOM_DONE, header));
        effects.push(Effect::Wake(wave.wake));
    } else if let Some(effect) = deliver(wave.notify, Notice { message: WOM_DONE, handle: handle.0, param: header }) {
        effects.push(effect);
    }
}

/// 装置 `handle` を今 `now` まで進め、返ったバッファに印を付け、起こすことを並べる。手続きの通知は通知のスレッドの列へ積む。
///
/// # 契約
/// - 拒む: 鳴らす前に読めないバッファ・返す前に読めない WAVEHDR は扱わない @test(prop_advancing_marks_returned_headers_and_plays_their_bytes)
/// - 後: 鳴らした分の音と、返ったバッファごとの通知 @test(prop_advancing_marks_returned_headers_and_plays_their_bytes)
///
/// # Errors
///
/// 読めないバッファや WAVEHDR。
pub fn advance(wave: &mut Wave, guest: &mut Guest<'_>, handle: Handle, now: Instant) -> Result<(Settled, Effects), Halt> {
    let (progress, settled) = wave.device.advance(now);
    let mut effects = Effects::new();
    for (data, len) in progress.played {
        // ゲストがバッファを外していれば、鳴らす音は無音とみなさずに実行を止める。
        let bytes = refuse_fault(guest.read_vec(Va::new(data), host_len(len)), WaveCase::BufferUnreadableBeforePlay)?;
        effects.push(Effect::Play { stream: handle.0, at: now, bytes });
    }
    for &header in &progress.done {
        mark_returned(guest, header, wave.width)?;
    }
    for header in progress.done {
        notify_done(wave, handle, header, &mut effects);
    }
    Ok((settled, effects))
}
