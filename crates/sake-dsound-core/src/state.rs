//! DirectSound の装置とバッファの状態。

use kome::{Instant, ObjectId, ThreadId};
use sake_save::Save;

use crate::creation::desc::Fallback;
use crate::object::{Stage, Version};
use crate::wave::Wave;
use crate::{clock, cursor, frame, lock};

/// IDirectSound の状態。
#[derive(Debug, Save)]
pub struct Device {
    /// 作った関数の版。
    pub version: Version,
    /// Initialize を済ませたか。
    pub stage: Stage,
    /// 協調レベル (0 はまだ据えていない)。
    pub coop_level: u32,
    /// 協調レベルを据えた窓。
    pub coop_hwnd: u32,
    /// 手放された一次バッファの状態。装置の一次バッファは一つで、鳴らしている状態や形式は、もう一度作っても残る
    /// (guest/dsoundrandom.golden の create)。
    pub primary_kept: Option<Box<Buffer>>,
}

/// 再生の状態 — 時計に錨を下ろした位置。
#[derive(Debug, Clone, Copy, Save)]
pub struct Play {
    /// 再生を始めた (または位置を据え直した) 時刻。
    pub anchor: Instant,
    /// 錨の時刻での位置 (バイト)。
    pub base: u32,
    /// ループするか。
    pub looping: bool,
}

/// 一つの通知の位置。
#[derive(Debug, Clone, Copy, Save)]
pub struct Notification {
    /// バッファの位置。0xffffffff は停止の通知。
    pub offset: u32,
    /// 知らせるイベントのハンドル。
    pub event: u32,
}

/// IDirectSoundBuffer の状態。
#[derive(Debug, Save)]
pub struct Buffer {
    /// 作った装置の版。
    pub version: Version,
    /// 一次バッファなら、作った装置のオブジェクト (協調レベルで SetFormat と Lock の答えが変わる)。
    pub primary: Option<u32>,
    /// 作ったときの制御のフラグ (DSBCAPS_CTRLFREQUENCY など)。
    pub flags: u32,
    /// バイト数。
    pub bytes: frame::FrameLen,
    /// 形式。
    pub wave: Wave,
    /// データの番地と確保した長さ。一次バッファは持たない。
    pub memory: Option<(u32, u32)>,
    /// 頼まれた算法を使えないことの知らせ方。
    pub fallback: Fallback,
    /// 音量 (100 分の 1 デシベル、0 から -10000)。
    pub volume: i32,
    /// パン (100 分の 1 デシベル、-10000 から 10000)。
    pub pan: i32,
    /// 周波数 (0 は元の rate)。
    pub freq: u32,
    /// 再生の状態。止まっていれば `None`。
    pub playing: Option<Play>,
    /// ホストへ渡し終えた位置。折り返しを含めたバイト数。閉じていれば None。
    pub output: Option<u64>,
    /// 止まっている位置 (バイト)。
    pub pos: u32,
    /// 通知の位置。
    pub notifications: Vec<Notification>,
    /// 通知のために最後に確かめた位置。
    pub notify_cursor: u32,
    /// 通知のために追う、折り返しを数える位置 (バイト)。
    pub notify_total: u64,
    /// 通知のために最後に確かめた時刻。
    pub notify_scan_time: Instant,
    /// 通知のために最後に確かめたとき再生していたか。
    pub notify_was_playing: bool,
    /// 通知のために最後に確かめたときループしていたか。
    pub notify_looping: bool,
    /// バッファから引いた IDirectSoundNotify (同じポインタを返すため)。
    pub notify_object: Option<u32>,
    /// 生きている IDirectSoundNotify がバッファの存続を支えている。
    pub notify_hold: bool,
    /// 通知のスレッドと起こす印。
    pub notify_service: Option<(ThreadId, ObjectId)>,
    /// このバッファを通して取った、外していない錠。
    pub held: Vec<lock::Held>,
}

impl Buffer {
    /// 再生中の設定にループの指定があるか。
    #[must_use]
    pub fn is_looping(&self) -> bool {
        self.playing.as_ref().is_some_and(|play| play.looping)
    }

    /// このオブジェクトの錠に `range` を足す ([`lock::hold`])。
    pub fn hold(&mut self, others: &[lock::Held], range: lock::Held) -> bool {
        lock::hold(&mut self.held, others, range)
    }

    /// このオブジェクトの錠を外す ([`lock::release`])。
    pub fn release(&mut self, first: Option<u32>, second: Option<u32>) -> lock::Release {
        lock::release(&mut self.held, first, second)
    }

    /// 書き込み位置 (バイト): 鳴っている間は再生位置の 10 ミリ秒先、止まっていれば再生位置。
    #[must_use]
    pub fn write_position(&self, now: Instant) -> u32 {
        let pos = self.seen_position(now);
        if !self.is_playing(now) {
            return pos;
        }
        clock::Ring(self.bytes.get()).write_position(pos, self.bytes_per_second())
    }

    /// 再生の周波数 — freq が 0 なら元の rate (dsound.golden の freq-after)。
    #[must_use]
    pub const fn frequency(&self) -> u32 {
        if self.freq == 0 { self.wave.rate } else { self.freq }
    }

    /// 一秒のバイト数 — 周波数 × ブロックの大きさ。
    #[must_use]
    pub fn bytes_per_second(&self) -> clock::Speed {
        clock::Speed::of(self.frequency(), self.wave.align)
    }

    /// 移動で飛ばした区間を鳴らさず、次の出力を移動先から始める。
    pub fn seek_output(&mut self) {
        if self.output.is_some() {
            self.output = Some(u64::from(frame::start(self.pos, self.wave.align)));
        }
    }

    /// 錨から時刻 `now` までに進んだバイト数。
    #[must_use]
    pub fn advanced(&self, play: Play, now: Instant) -> u64 {
        self.bytes_per_second().advanced(clock::Nanos(now.nanos()).since(clock::Nanos(play.anchor.nanos())))
    }

    /// 時刻 `now` の再生位置。ループならバイト数で回り、ループでなければ終わりで止まる。
    #[must_use]
    pub fn position(&self, now: Instant) -> u32 {
        match self.playing {
            Some(play) => {
                let pos = clock::Total::from_base(play.base, self.advanced(play, now));
                cursor::position(self.bytes.get(), pos.0, play.looping)
            }
            None => self.pos,
        }
    }

    /// ゲストに見える、時刻 `now` の位置。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 再生位置を含むフレームの頭。終わりまで鳴って止まったバッファは 0 @test(sake::guests dsodd::the_default_host_matches_windows)
    #[must_use]
    pub fn seen_position(&self, now: Instant) -> u32 {
        if self.playing.is_some() && !self.is_playing(now) {
            return 0;
        }
        frame::start(self.position(now), self.wave.align)
    }

    /// 再生しているか — ループでなければ終わりに着くと止まる。
    #[must_use]
    pub fn is_playing(&self, now: Instant) -> bool {
        match self.playing {
            Some(play) => {
                if play.looping {
                    true
                } else {
                    clock::Total::from_base(play.base, self.advanced(play, now)).0 < u64::from(self.bytes.get())
                }
            }
            None => false,
        }
    }
}
