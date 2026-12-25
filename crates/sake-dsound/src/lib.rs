//! DirectSound: dsound.dll の `DirectSoundCreate` と、IDirectSound・IDirectSoundBuffer の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。
//! バッファの音のデータはゲストのメモリに置き、Lock はその番地を返す。再生の位置は時計に
//! 錨を下ろして進める。返す値は Windows 実機の出力 (guest/dsound.golden) で確かめる。

#[cfg(flux)]
extern crate flux_core;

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
mod playback;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod cursor_tests;
mod stage;
pub mod vtables;
mod version;
mod wave;

use sake_save::Save;
use sake_num::Clamped;
use std::collections::BTreeMap;

use kome::{Instant, ObjectId, ThreadId};

use self::stage::Stage;
use sake::win::companions::Deed;
use sake::win::leaf::{Aggregation, Class, Hooks, Maker, enter};
use sake::win::ole32::com::guid;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(crate) struct Object {
    /// 参照の数。
    #[save(1)]
    pub(crate) refs: u32,
    /// 種類と状態。
    #[save(2)]
    pub(crate) kind: Kind,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// IDirectSound。
    #[save(1)]
    Device(#[save(1)] Device),
    /// IDirectSound の IUnknown — 実機は本体とは別のポインタを返す (dsound.golden の qi-unk-same=0)。
    /// 参照の数は別に数える。
    #[save(2)]
    DeviceUnknown {
        /// IDirectSound のオブジェクト。
        #[save(1)]
        device: u32,
        /// 装置の参照を一つ持つか (CoCreateInstance が IID_IUnknown で作った装置は、この facade だけが支える)。
        #[save(2)]
        holds: bool,
    },
    /// IDirectSoundBuffer。
    #[save(3)]
    Buffer(#[save(1)] Buffer),
    /// IDirectSoundBuffer の IUnknown — 本体とは別のポインタ (dsound.golden の buf-unk-same=0)。
    #[save(4)]
    BufferUnknown {
        /// IDirectSoundBuffer のオブジェクト。
        #[save(1)]
        buffer: u32,
    },
    /// IDirectSoundNotify。
    #[save(5)]
    Notify {
        /// 通知する IDirectSoundBuffer のオブジェクト。
        #[save(1)]
        buffer: u32,
    },
    /// IDirectSoundNotify の IUnknown。
    #[save(6)]
    NotifyUnknown {
        /// IDirectSoundNotify のオブジェクト。
        #[save(1)]
        notify: u32,
    },
}

/// 装置を作った関数の版 (DirectSoundCreate は 7、DirectSoundCreate8 は 8)。8 の装置は IDirectSound8 の照会と
/// VerifyCertification と 0x24 バイトの DSBUFFERDESC を受け、その装置のバッファは IDirectSoundBuffer8 の照会を受ける
/// (Windows 実機 guest/dsound8.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Version {
    /// DirectSoundCreate の装置。
    #[save(1)]
    Seven,
    /// DirectSoundCreate8 の装置。
    #[save(2)]
    Eight,
}

/// IDirectSound の状態。
#[derive(Debug, Save)]
pub(crate) struct Device {
    /// 作った関数の版。
    #[save(1)]
    pub(crate) version: Version,
    /// Initialize を済ませたか。
    #[save(2)]
    pub(crate) stage: Stage,
    /// 協調レベル (0 はまだ据えていない)。
    #[save(3)]
    pub(crate) coop_level: u32,
    /// 協調レベルを据えた窓。
    #[save(4)]
    pub(crate) coop_hwnd: u32,
}

/// 再生の状態 — 時計に錨を下ろした位置。
#[derive(Debug, Clone, Copy, Save)]
pub(crate) struct Play {
    /// 再生を始めた (または位置を据え直した) 時刻。
    #[save(1)]
    pub(crate) anchor: Instant,
    /// 錨の時刻での位置 (バイト)。
    #[save(2)]
    pub(crate) base: u32,
    /// ループするか。
    #[save(3)]
    pub(crate) looping: bool,
}

/// 一つの通知の位置。
#[derive(Debug, Clone, Copy, Save)]
pub(crate) struct Notification {
    /// バッファの位置。0xffffffff は停止の通知。
    #[save(1)]
    pub(crate) offset: u32,
    /// 知らせるイベントのハンドル。
    #[save(2)]
    pub(crate) event: u32,
}

/// IDirectSoundBuffer の状態。
#[derive(Debug, Save)]
pub(crate) struct Buffer {
    /// 作った装置の版。
    #[save(1)]
    pub(crate) version: Version,
    /// 一次バッファなら、作った装置のオブジェクト (協調レベルで SetFormat と Lock の答えが変わる)。
    #[save(2)]
    pub(crate) primary: Option<u32>,
    /// 作ったときの制御のフラグ (DSBCAPS_CTRLFREQUENCY など)。
    #[save(3)]
    pub(crate) flags: u32,
    /// バイト数。
    #[save(4)]
    pub(crate) bytes: frame::FrameLen,
    /// 形式。
    #[save(5)]
    wave: wave::Wave,
    /// データの番地と確保した長さ。一次バッファは持たない。
    #[save(6)]
    pub(crate) memory: Option<(u32, u32)>,
    /// 音量 (100 分の 1 デシベル、0 から -10000)。
    #[save(7)]
    pub(crate) volume: i32,
    /// パン (100 分の 1 デシベル、-10000 から 10000)。
    #[save(8)]
    pub(crate) pan: i32,
    /// 周波数 (0 は元の rate)。
    #[save(9)]
    pub(crate) freq: u32,
    /// 再生の状態。止まっていれば `None`。
    #[save(10)]
    pub(crate) playing: Option<Play>,
    /// ホストへ渡し終えた位置。折り返しを含めたバイト数。閉じていれば None。
    #[save(11)]
    pub(crate) output: Option<u64>,
    /// 止まっている位置 (バイト)。
    #[save(12)]
    pub(crate) pos: u32,
    /// 通知の位置。
    #[save(13)]
    pub(crate) notifications: Vec<Notification>,
    /// 通知のために最後に確かめた位置。
    #[save(14)]
    pub(crate) notify_cursor: u32,
    /// 通知のために追う、折り返しを数える位置 (バイト)。
    #[save(15)]
    pub(crate) notify_total: u64,
    /// 通知のために最後に確かめた時刻。
    #[save(16)]
    pub(crate) notify_scan_time: Instant,
    /// 通知のために最後に確かめたとき再生していたか。
    #[save(17)]
    pub(crate) notify_was_playing: bool,
    /// 通知のために最後に確かめたときループしていたか。
    #[save(18)]
    pub(crate) notify_looping: bool,
    /// バッファから引いた IDirectSoundNotify (同じポインタを返すため)。
    #[save(19)]
    pub(crate) notify_object: Option<u32>,
    /// 生きている IDirectSoundNotify がバッファの存続を支えている。
    #[save(20)]
    pub(crate) notify_hold: bool,
    /// 通知のスレッドと起こす印。
    #[save(21)]
    pub(crate) notify_service: Option<(ThreadId, ObjectId)>,
}

/// 再生位置と通知の走査で同じ終端の規則を使う。
///
/// # 契約
/// - 後: ループは周回を除いた位置、それ以外は終端で停止。長さ 0 の位置は 0 @test(exhaustive_playback_cursors)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn cursor(size: u32, total: u64, looping: bool) -> u32 {
    let end = u64::from(size);
    let position = if looping { total.checked_rem(end).unwrap_or(0) } else { total.min(end) };
    u32::clamped(position)
}

impl Buffer {
    /// 再生中の設定にループの指定があるか。
    fn is_looping(&self) -> bool {
        self.playing.as_ref().is_some_and(|play| play.looping)
    }

    /// 再生の周波数 — freq が 0 なら元の rate (dsound.golden の freq-after)。
    pub(crate) const fn frequency(&self) -> u32 {
        if self.freq == 0 { self.wave.rate } else { self.freq }
    }

    /// 一秒のバイト数 — 周波数 × ブロックの大きさ。
    pub(crate) fn bytes_per_second(&self) -> u64 {
        u64::from(self.frequency()).saturating_mul(u64::from(self.wave.align))
    }

    /// 錨から時刻 `now` までに進んだバイト数。
    fn advanced(&self, play: Play, now: Instant) -> u64 {
        let elapsed = now.nanos().saturating_sub(play.anchor.nanos());
        let scaled = u128::from(elapsed).saturating_mul(u128::from(self.bytes_per_second()));
        let advanced = scaled.checked_div(1_000_000_000u128).unwrap_or(0);
        u64::clamped(advanced)
    }

    /// 時刻 `now` の再生位置。ループならバイト数で回り、ループでなければ終わりで止まる。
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
    pub(crate) fn seen_position(&self, now: Instant) -> u32 {
        if self.playing.is_some() && !self.is_playing(now) {
            return 0;
        }
        frame::start(self.position(now), self.wave.align)
    }

    /// 再生しているか — ループでなければ終わりに着くと止まる。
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
#[derive(Debug, Default, Save)]
pub struct Dsound {
    /// COM の区画の番地からオブジェクトへ。
    #[save(1)]
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 通知のスレッドからバッファのオブジェクトへ。
    #[save(2)]
    pub(crate) services: BTreeMap<ThreadId, (u32, ObjectId)>,
}

sake::win::leaf::leaf!(Dsound, Dsound, interfaces &vtables::INTERFACES, classes &CLASSES, hooks Hooks { serve: Some(notify::service), release_host: Some(playback::release_host), ..Hooks::NONE });

/// CLSID_DirectSound {47D4D946-62E8-11CF-93BC-444553540000}。
const CLSID_DIRECT_SOUND: [u8; 16] = guid(0x47D4_D946, 0x62E8, 0x11CF, [0x93, 0xBC, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);
/// CLSID_DirectSound8 {3901CC3F-84B5-4FA4-BA35-AA8172B8A09B}。
const CLSID_DIRECT_SOUND8: [u8; 16] = guid(0x3901_CC3F, 0x84B5, 0x4FA4, [0xBA, 0x35, 0xAA, 0x81, 0x72, 0xB8, 0xA0, 0x9B]);

/// CoCreateInstance で作れるクラス。
static CLASSES: [Class; 2] = [
    Class { ids: &[CLSID_DIRECT_SOUND], deed: Deed::SoundClass, aggregation: Aggregation::Refused, make: Maker(|loans, process, at, _, iid| api::activate(&mut enter(loans, process, at)?, Version::Seven, iid)) },
    Class { ids: &[CLSID_DIRECT_SOUND8], deed: Deed::SoundClass, aggregation: Aggregation::Refused, make: Maker(|loans, process, at, _, iid| api::activate(&mut enter(loans, process, at)?, Version::Eight, iid)) },
];

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: [&[sake::win::api::Api]; 1] = [
    &api::APIS,
];

impl sake::win::ctx::SetsLastError for Dsound {}
