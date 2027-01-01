//! 共有モードの出力の流れ: 溜まったフレームの列、区画の貸し借り、装置の時計。
//!
//! 装置は全体で一つの 10 ミリ秒の格子で動き、鳴っている流れから格子の境ごとに 480 フレームを (溜まりが少なければあるだけ) 取る。空になっても
//! 止まらない (guest/wasapirender.golden)。

use sake_save::Save;
use std::collections::VecDeque;

use kome::Instant;
use sake_num::{Absent, OrAbsent as _, host_len};

use self::position::Position;
use self::volume::Master;
use super::format::{Layout, RATE};

/// 装置が一度に取る時間 (ナノ秒)。
const PERIOD_NANOS: u64 = 10_000_000;
/// 区画の最も少ないフレームの数 (guest/wasapiclient.golden の length)。
const LEAST_FRAMES: u64 = 1056;
/// 一秒の、100 ナノ秒の数。
const UNITS: u64 = 10_000_000;
/// 溜まりの一つのサンプルのバイト数 (16 ビット)。
const KEPT_SAMPLE: usize = 2;

/// 長さ `length` (100 ナノ秒の数) を頼まれた区画のフレームの数。
///
/// # 契約
/// - 後: 長さの間のフレームの数を四捨五入した数で、少なくとも 1056 @kani(wasapi_buffer_frames) @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::sig(fn(u64) -> u64{v: v >= 1056})]
#[must_use]
pub const fn frames_for(length: u64) -> u64 {
    let frames = length.saturating_mul(48).saturating_add(5_000).wrapping_div(10_000);
    if frames < LEAST_FRAMES { LEAST_FRAMES } else { frames }
}

const _: () = assert!(UNITS == 10_000 * 1_000 && RATE == 48 * 1_000);

/// 時刻 `now` までに過ぎた、装置の格子の境の数。
const fn grid(now: Instant) -> u64 {
    now.nanos().wrapping_div(PERIOD_NANOS)
}

mod pace;
pub mod position;
pub mod volume;
pub use self::pace::Pace;
use self::pace::taken;

/// GetBuffer の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Lent {
    /// 貸した。
    Whole,
    /// 0 フレームを頼まれた (何も貸さない)。
    Nothing,
    /// もう貸してある。
    Already,
    /// 空きより多い。
    TooMany,
}

/// ReleaseBuffer の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Returned {
    /// 貸した区画の頭の `0` フレームを受け取った。
    Taken(u32),
    /// 貸していない。
    NotLent,
    /// 貸してあるときの知らない旗。
    BadFlags,
    /// 貸した数より多い。
    TooMany,
}

/// 区画 `frames` フレーム・溜まり `queued` の流れから、`lent` を貸してあるときに `wanted` フレームを借りる。
///
/// # 契約
/// - 後: 貸してあれば `Already`、0 なら `Nothing`、空きより多ければ `TooMany`、他は `Whole` @kani(wasapi_lending) @test(sake::guests wasapirender::the_default_host_matches_windows)
const fn lend(frames: u32, queued: u32, lent: Option<u32>, wanted: u32) -> Lent {
    if lent.is_some() {
        Lent::Already
    } else if wanted == 0 {
        Lent::Nothing
    } else if wanted > frames.saturating_sub(queued) {
        Lent::TooMany
    } else {
        Lent::Whole
    }
}

/// `lent` を貸してあるときに、知っている旗か (`known`) と `given` フレームを返す。
///
/// # 契約
/// - 後: 貸していなければ、0 は受け取り、他は `NotLent`。貸してあれば、知らない旗 (`known` が偽) は `BadFlags`、貸した数より多ければ `TooMany`、他は `Taken` @kani(wasapi_lending) @test(sake::guests wasapirender::the_default_host_matches_windows)
const fn give_back(lent: Option<u32>, given: u32, known: bool) -> Returned {
    match lent {
        None if given == 0 => Returned::Taken(0),
        None => Returned::NotLent,
        Some(_) if !known => Returned::BadFlags,
        Some(lent) if given > lent => Returned::TooMany,
        Some(_) => Returned::Taken(given),
    }
}

/// 流れの区画。
#[derive(Clone, Copy, Debug)]
pub struct Area {
    /// フレームの数。
    pub frames: u32,
    /// ゲストの番地。
    pub base: u32,
}

/// 用意した流れ。
#[derive(Debug, Save)]
pub struct Stream {
    /// フレームの形。
    pub layout: Layout,
    /// 装置が取る速さ。
    pub pace: Pace,
    /// 区画のフレームの数。
    pub frames: u32,
    /// 貸す区画のゲストの番地。
    pub base: u32,
    /// 出力の面 (参照があるとき)。
    pub render: Option<u32>,
    /// IAudioClock (参照があるとき)。
    pub clock: Option<u32>,
    /// ISimpleAudioVolume (参照があるとき)。
    pub simple: Option<u32>,
    /// IAudioStreamVolume (参照があるとき)。
    pub levels: Option<u32>,
    /// セッションの GUID。
    pub session: [u8; 16],
    /// セッションの音量 (同じセッションの流れは同じ値)。
    pub master: Master,
    /// チャンネルごとの音量のビット。
    pub channels: Vec<u32>,
    /// 再生の位置。
    position: Position,
    /// 止まるか装置を進めるまでに数えた、装置の周期の数。
    periods: u64,
    /// もう一度の Initialize を断ったか (その後の GetStreamLatency が失敗する)。
    pub refused_again: bool,
    /// 装置の周期ごとにイベントで知らせる流れ (AUDCLNT_STREAMFLAGS_EVENTCALLBACK)。
    pub evented: bool,
    /// 溜まったフレーム (16 ビットに直したもの)。
    queue: VecDeque<u8>,
    /// 溜まったフレームの数。
    queued: u32,
    /// 貸してあるフレームの数。
    lent: Option<u32>,
    /// 鳴っていれば、取り終えた格子の境の数。
    running: Option<u64>,
}

impl Stream {
    /// 何も溜まっていない、止まっている流れ。
    ///
    /// # 契約
    /// - 後: `area` の空の区画の流れ @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub fn new(layout: Layout, area: Area) -> Stream {
        let Area { frames, base } = area;
        let channels = vec![volume::FULL; usize::from(layout.channels)];
        let (position, master) = (Position::new(RATE), Master { level: volume::FULL, muted: 0 });
        Stream { layout, pace: Pace::Device, frames, base, render: None, clock: None, simple: None, levels: None, session: [0; 16], master, channels, position, periods: 0, refused_again: false, evented: false, queue: VecDeque::new(), queued: 0, lent: None, running: None }
    }

    /// 流れのフレームの周波数。
    ///
    /// # 契約
    /// - 後: 作った時の周波数 @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.position.rate
    }

    /// フレームの周波数を `rate` にする (返される前)。
    ///
    /// # 契約
    /// - 後: 位置は 0 で、`rate` で進む @test(a_converting_stream_is_primed_once)
    pub const fn retime(&mut self, rate: u32) {
        self.position = Position::new(rate);
    }

    /// 溜まっているフレームの数。
    ///
    /// # 契約
    /// - 後: 返されて、まだ装置が取っていないフレームの数 @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub const fn queued(&self) -> u32 {
        self.queued
    }

    /// 装置を時刻 `now` まで進め、取ったフレームを返す。
    ///
    /// # 契約
    /// - 拒む: 止まっているか、取ったものが無ければ `None`
    /// - 後: 鳴っていれば、過ぎた格子の境の分 ([`Pace::wanted`]) を溜まりから取る。取ったら、その境を数える @test(the_device_takes_a_period_at_each_grid_line) @test(a_converting_stream_is_primed_once)
    #[flux_rs::spec(fn(&mut Self, Instant) -> Option<Vec<u8>>)]
    pub fn settle(&mut self, now: Instant) -> Option<Vec<u8>> {
        let from = self.running?;
        let line = grid(now);
        self.running = Some(line);
        let passed = line.saturating_sub(from);
        self.periods = self.periods.saturating_add(passed);
        let count = taken(self.queued, self.pace.wanted(passed));
        if count == 0 {
            return None;
        }
        if let Pace::Converting { periods, .. } = &mut self.pace {
            *periods = periods.saturating_add(passed);
        }
        self.queued = self.queued.saturating_sub(count);
        let bytes = host_len(count).saturating_mul(self.kept_frame()).min(self.queue.len());
        let mut taken: Vec<u8> = self.queue.drain(..bytes).collect();
        volume::apply(&mut taken, self.master, &self.channels);
        Some(taken)
    }

    /// 溜まりの一つのフレームのバイト数。
    ///
    /// # 契約
    /// - 後: チャンネルごとに 16 ビット @test(a_converting_stream_is_primed_once)
    fn kept_frame(&self) -> usize {
        usize::from(self.layout.channels).saturating_mul(KEPT_SAMPLE)
    }

    /// 時刻 `now` に鳴らし始める。
    ///
    /// # 契約
    /// - 後: 止まっていれば鳴らし始めて真、鳴っていれば偽 @test(the_device_takes_a_period_at_each_grid_line)
    pub const fn start(&mut self, now: Instant) -> bool {
        if self.running.is_some() {
            return false;
        }
        self.running = Some(grid(now));
        self.position.start(now);
        true
    }

    /// 時刻 `now` に止める (溜まりは残る)。
    ///
    /// # 契約
    /// - 後: 鳴っていたなら真で、再生の位置は装置が取った所まで進む @test(the_device_takes_a_period_at_each_grid_line)
    pub fn stop(&mut self, now: Instant) -> bool {
        if self.running.take().is_none() {
            return false;
        }
        let written = self.position.written;
        self.position.stop(now, written.saturating_sub(u64::from(self.queued)));
        true
    }

    /// 時刻 `now` の再生の位置 (フレーム)。
    ///
    /// # 契約
    /// - 後: [`Position::at`] の答え @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub fn position(&self, now: Instant) -> u64 {
        self.position.at(now)
    }

    /// 時刻 `now` の装置の位置 (フレーム): 鳴っていた間に過ぎた周期の分。
    ///
    /// # 契約
    /// - 後: 周期のフレームの数の倍数で、戻らない @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub fn device_position(&self, now: Instant) -> u64 {
        let ahead = self.running.map(|from| grid(now).saturating_sub(from)).absent(Absent::Unset, 0);
        self.periods.saturating_add(ahead).saturating_mul(u64::from(self::pace::PERIOD_FRAMES))
    }

    /// 鳴っているか。
    ///
    /// # 契約
    /// - 後: 鳴っていれば真 @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// 区画を貸してあるか。
    ///
    /// # 契約
    /// - 後: 貸してあれば真 @test(a_returned_part_is_queued_and_ends_the_loan)
    #[must_use]
    pub const fn is_lent(&self) -> bool {
        self.lent.is_some()
    }

    /// 溜まりを捨てる。
    ///
    /// # 契約
    /// - 後: 溜まりが空 @test(the_device_takes_a_period_at_each_grid_line)
    pub fn clear(&mut self) {
        self.queued = 0;
        self.queue.clear();
        self.position.clear();
    }

    /// `wanted` フレームを貸す。
    ///
    /// # 契約
    /// - 後: [`lend`] の答えで、`Whole` なら貸してあることになる @test(a_returned_part_is_queued_and_ends_the_loan)
    #[flux_rs::spec(fn(&mut Self, u32) -> Lent)]
    pub fn borrow(&mut self, wanted: u32) -> Lent {
        let answer = lend(self.frames, self.queued(), self.lent, wanted);
        if answer == Lent::Whole {
            self.lent = Some(wanted);
        }
        answer
    }

    /// 知っている旗か (`known`) と `given` フレームを返す答え (受け取るなら貸していないことになる)。
    ///
    /// # 契約
    /// - 後: [`give_back`] の答えで、`Taken` なら貸していないことになる @test(a_returned_part_is_queued_and_ends_the_loan)
    #[flux_rs::spec(fn(&mut Self, u32, bool) -> Returned)]
    pub const fn finish(&mut self, given: u32, known: bool) -> Returned {
        let answer = give_back(self.lent, given, known);
        if matches!(answer, Returned::Taken(_)) {
            self.lent = None;
        }
        answer
    }

    /// 時刻 `now` に返されたフレームを溜まりの終わりに足す。`bytes` が `None` なら無音の `frames` フレーム。
    ///
    /// # 契約
    /// - 前: `frames` は [`Stream::finish`] が受け取った数で、`bytes` があればその数のフレームの中身 @caller
    /// - 後: 溜まりが `frames` フレーム増える @test(a_returned_part_is_queued_and_ends_the_loan)
    #[flux_rs::spec(fn(&mut Self, Instant, u32, Option<&[u8]>))]
    pub fn append(&mut self, now: Instant, frames: u32, bytes: Option<&[u8]>) {
        self.position.wrote(now, frames);
        self.queued = self.queued.saturating_add(frames);
        if let Some(bytes) = bytes {
            self.queue.extend(self.layout.sample.sixteen(bytes));
        } else {
            let silent = host_len(frames).saturating_mul(self.kept_frame());
            self.queue.extend(core::iter::repeat_n(0u8, silent));
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
