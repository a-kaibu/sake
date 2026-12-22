//! DirectSound: dsound.dll の `DirectSoundCreate` と、IDirectSound・IDirectSoundBuffer の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`super::ole32::com`]) で、その番地から状態を引く。
//! バッファの音のデータはゲストのメモリに置き、Lock はその番地を返す。再生の位置は時計に
//! 錨を下ろして進める。返す値は Windows 実機の出力 (guest/dsound.golden) で確かめる。

pub mod cases;
pub mod api;
pub mod buffer;
mod frame;
mod gain;
mod device;
mod endpoint;
mod lock;
mod needs;
pub mod notify;
pub(crate) mod playback;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod cursor_tests;
mod stage;
pub mod vtables;
mod version;

use std::collections::BTreeMap;

use kome::{Instant, ObjectId, ThreadId};

use crate::win::ctx::DllState;
use crate::win::{Core, Windows};
use self::stage::Stage;

/// 一つのオブジェクト。
#[derive(Debug)]
pub(crate) struct Object {
    /// 参照の数。
    pub(crate) refs: u32,
    /// 種類と状態。
    pub(crate) kind: Kind,
}

/// オブジェクトの種類。
#[derive(Debug)]
pub(crate) enum Kind {
    /// IDirectSound。
    Device(Device),
    /// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
    /// 参照の数は別に数える。
    DeviceUnknown {
        /// IDirectSound のオブジェクト。
        device: u32,
        /// 装置の参照を一つ持つか (CoCreateInstance が IID_IUnknown で作った装置は、この facade だけが支える)。
        holds: bool,
    },
    /// IDirectSoundBuffer。
    Buffer(Buffer),
    /// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
    BufferUnknown {
        /// IDirectSoundBuffer のオブジェクト。
        buffer: u32,
    },
    /// IDirectSoundNotify。
    Notify {
        /// 通知する IDirectSoundBuffer のオブジェクト。
        buffer: u32,
    },
    /// IDirectSoundNotify の IUnknown。
    NotifyUnknown {
        /// IDirectSoundNotify のオブジェクト。
        notify: u32,
    },
}

/// 装置を作った関数の版 (DirectSoundCreate は 7、DirectSoundCreate8 は 8)。8 の装置は IDirectSound8 の照会と
/// VerifyCertification と 0x24 バイトの DSBUFFERDESC を受け、その装置のバッファは IDirectSoundBuffer8 の照会を受ける
/// (Windows 実機 guest/dsound8.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Version {
    /// DirectSoundCreate の装置。
    Seven,
    /// DirectSoundCreate8 の装置。
    Eight,
}

/// IDirectSound の状態。
#[derive(Debug)]
pub(crate) struct Device {
    /// 作った関数の版。
    pub(crate) version: Version,
    /// Initialize を済ませたか。
    pub(crate) stage: Stage,
    /// 協調レベル (0 はまだ据えていない)。
    pub(crate) coop_level: u32,
    /// 協調レベルを据えた窓。
    pub(crate) coop_hwnd: u32,
}

/// 再生の状態 — 時計に錨を下ろした位置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Play {
    /// 再生を始めた (または位置を据え直した) 時刻。
    pub(crate) anchor: Instant,
    /// 錨の時刻での位置 (バイト)。
    pub(crate) base: u32,
    /// ループするか。
    pub(crate) looping: bool,
}

/// 一つの通知の位置。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Notification {
    /// バッファの位置。0xffffffff は停止の通知。
    pub(crate) offset: u32,
    /// 知らせるイベントのハンドル。
    pub(crate) event: u32,
}

/// IDirectSoundBuffer の状態。
#[derive(Debug)]
pub(crate) struct Buffer {
    /// 作った装置の版。
    pub(crate) version: Version,
    /// 一次バッファなら、作った装置のオブジェクト (協調レベルで SetFormat と Lock の答えが変わる)。
    pub(crate) primary: Option<u32>,
    /// 作ったときの制御のフラグ (DSBCAPS_CTRLFREQUENCY など)。
    pub(crate) flags: u32,
    /// バイト数。
    pub(crate) bytes: frame::FrameLen,
    /// 形式 — 一秒のバイト数・チャンネル数・ビット・ブロックの大きさ。
    pub(crate) rate: u32,
    /// チャンネル数。
    pub(crate) channels: u16,
    /// 一つの値のビット数。
    pub(crate) bits: u16,
    /// ブロックの大きさ (一つのフレームのバイト数)。
    pub(crate) align: u16,
    /// データの番地と確保した長さ。一次バッファは持たない。
    pub(crate) memory: Option<(u32, u32)>,
    /// 音量 (100 分の 1 デシベル、0 から -10000)。
    pub(crate) volume: i32,
    /// パン (100 分の 1 デシベル、-10000 から 10000)。
    pub(crate) pan: i32,
    /// 周波数 (0 は元の rate)。
    pub(crate) freq: u32,
    /// 再生の状態。止まっていれば `None`。
    pub(crate) playing: Option<Play>,
    /// ホストへ渡し終えた位置。折り返しを含めたバイト数。閉じていれば None。
    pub(crate) output: Option<u64>,
    /// 止まっている位置 (バイト)。
    pub(crate) pos: u32,
    /// 通知の位置。
    pub(crate) notifications: Vec<Notification>,
    /// 通知のために最後に確かめた位置。
    pub(crate) notify_cursor: u32,
    /// 通知のために追う、折り返しを数える位置 (バイト)。
    pub(crate) notify_total: u64,
    /// 通知のために最後に確かめた時刻。
    pub(crate) notify_scan_time: Instant,
    /// 通知のために最後に確かめたとき再生していたか。
    pub(crate) notify_was_playing: bool,
    /// 通知のために最後に確かめたときループしていたか。
    pub(crate) notify_looping: bool,
    /// バッファから引いた IDirectSoundNotify (同じポインタを返すため)。
    pub(crate) notify_object: Option<u32>,
    /// 生きている IDirectSoundNotify がバッファの存続を支えている。
    pub(crate) notify_hold: bool,
    /// 通知のスレッドと起こす印。
    pub(crate) notify_service: Option<(ThreadId, ObjectId)>,
}

/// 再生位置と通知の走査で同じ終端の規則を使う。
///
/// # 契約
/// - 後: ループは周回を除いた位置、それ以外は終端で停止。長さ 0 の位置は 0 @test(exhaustive_playback_cursors)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u64, bool) -> u32)]
fn cursor(size: u32, total: u64, looping: bool) -> u32 {
    let end = u64::from(size);
    let position = if looping { total.checked_rem(end).unwrap_or(0) } else { total.min(end) };
    u32::try_from(position).unwrap_or(size)
}

impl Buffer {
    /// # 契約
    /// - 後: 再生中の設定にループの指定があるか
    fn is_looping(&self) -> bool {
        self.playing.as_ref().is_some_and(|play| play.looping)
    }

    /// 再生の周波数 — freq が 0 なら元の rate (dsound.golden の freq-after)。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 再生の一秒のサンプル数
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) const fn frequency(&self) -> u32 {
        if self.freq == 0 { self.rate } else { self.freq }
    }

    /// 一秒のバイト数 — 周波数 × ブロックの大きさ。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 再生の一秒のバイト数
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub(crate) fn bytes_per_second(&self) -> u64 {
        u64::from(self.frequency()).saturating_mul(u64::from(self.align))
    }

    /// 錨から時刻 `now` までに進んだバイト数。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 経過した時間に再生の速度を掛けたバイト数
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Play, Instant) -> u64)]
    fn advanced(&self, play: Play, now: Instant) -> u64 {
        let elapsed = now.nanos().saturating_sub(play.anchor.nanos());
        let scaled = u128::from(elapsed).saturating_mul(u128::from(self.bytes_per_second()));
        let advanced = scaled.checked_div(1_000_000_000u128).unwrap_or(0);
        u64::try_from(advanced).unwrap_or(u64::MAX)
    }

    /// 時刻 `now` の再生位置。ループならバイト数で回り、ループでなければ終わりで止まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 再生位置 (バイト)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Instant) -> u32)]
    pub(crate) fn position(&self, now: Instant) -> u32 {
        match self.playing {
            Some(play) => {
                let pos = u64::from(play.base).saturating_add(self.advanced(play, now));
                cursor(self.bytes.get(), pos, play.looping)
            }
            None => self.pos,
        }
    }

    /// ゲストに見える、時刻 `now` の位置。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 再生位置を含むフレームの頭。終わりまで鳴って止まったバッファは 0 @test(sake::guests dsodd::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Instant) -> u32)]
    pub(crate) fn seen_position(&self, now: Instant) -> u32 {
        if self.playing.is_some() && !self.is_playing(now) {
            return 0;
        }
        frame::start(self.position(now), self.align)
    }

    /// 再生しているか — ループでなければ終わりに着くと止まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 時刻 `now` に再生のビットが立つか
    pub(crate) fn is_playing(&self, now: Instant) -> bool {
        match self.playing {
            Some(play) => {
                if play.looping {
                    true
                } else {
                    u64::from(play.base).saturating_add(self.advanced(play, now)) < u64::from(self.bytes.get())
                }
            }
            None => false,
        }
    }
}

/// dsound.dll の状態。
#[derive(Debug, Default)]
pub struct Dsound {
    /// COM の区画の番地からオブジェクトへ。
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 通知のスレッドからバッファのオブジェクトへ。
    pub(crate) services: BTreeMap<ThreadId, (u32, ObjectId)>,
}

impl DllState for Dsound {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.dsound, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.dsound
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Dsound`] の [`crate::win::api::Dll::tables`])。win/dsound/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for Dsound {}
