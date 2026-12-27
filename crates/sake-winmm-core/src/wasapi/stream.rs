//! 共有モードの出力の流れ: 溜まったフレームの列、区画の貸し借り、装置の時計。
//!
//! 装置は全体で一つの 10 ミリ秒の格子で動き、鳴っている流れから格子の境ごとに 480 フレームを (溜まりが少なければあるだけ) 取る。空になっても
//! 止まらない (guest/wasapirender.golden)。

use sake_save::Save;
use std::collections::VecDeque;

use kome::Instant;
use sake_num::host_len;

use super::format::{RATE, Sample};

/// 装置が一度に取る時間 (ナノ秒)。
const PERIOD_NANOS: u64 = 10_000_000;
/// 装置が一度に取るフレームの数。
const PERIOD_FRAMES: u32 = 480;
/// 区画の最も少ないフレームの数 (guest/wasapiclient.golden の length)。
const LEAST_FRAMES: u32 = 1056;
/// 区画の長さの、測った最も長い値 (100 ナノ秒の数。3 秒)。
const LONGEST: u64 = 30_000_000;
/// 一秒の、100 ナノ秒の数。
const UNITS: u64 = 10_000_000;
/// 溜まりの一つのフレームのバイト数 (16 ビットの 2 チャンネル)。
const KEPT_FRAME: usize = 4;

/// 長さ `length` (100 ナノ秒の数) を頼まれた区画のフレームの数。
///
/// # 契約
/// - 拒む: 測った長さ (3 秒) より長ければ `None`
/// - 後: 長さの間のフレームの数を四捨五入した数で、少なくとも 1056 @kani(wasapi_buffer_frames) @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::sig(fn(u64) -> Option<u32{v: v >= 1056}>)]
#[must_use]
pub const fn frames_for(length: u64) -> Option<u32> {
    if length > LONGEST {
        return None;
    }
    let frames = length.saturating_mul(48).saturating_add(5_000).wrapping_div(10_000);
    let [b0, b1, b2, b3, _, _, _, _] = frames.to_le_bytes();
    let frames = u32::from_le_bytes([b0, b1, b2, b3]);
    Some(if frames < LEAST_FRAMES { LEAST_FRAMES } else { frames })
}

const _: () = assert!(UNITS == 10_000 * 1_000 && RATE == 48 * 1_000);

/// 時刻 `now` までに過ぎた、装置の格子の境の数。
const fn grid(now: Instant) -> u64 {
    now.nanos().wrapping_div(PERIOD_NANOS)
}

/// 溜まりが `queued` フレームの流れから、格子の境を `passed` 回過ぎる間に取るフレームの数。
///
/// # 契約
/// - 後: 境ごとに 480 で、溜まりより多くはない @kani(wasapi_taken) @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::sig(fn(queued: u32, u64) -> u32{v: v <= queued})]
fn taken(queued: u32, passed: u64) -> u32 {
    match u32::try_from(passed.saturating_mul(u64::from(PERIOD_FRAMES))) {
        Ok(wanted) if wanted < queued => wanted,
        _ => queued,
    }
}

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
    /// サンプルの表し方。
    #[save(1)]
    pub sample: Sample,
    /// 区画のフレームの数。
    #[save(2)]
    pub frames: u32,
    /// 貸す区画のゲストの番地。
    #[save(3)]
    pub base: u32,
    /// 出力の面 (参照があるとき)。
    #[save(4)]
    pub render: Option<u32>,
    /// もう一度の Initialize を断ったか (その後の GetStreamLatency が失敗する)。
    #[save(5)]
    pub refused_again: bool,
    /// 溜まったフレーム (16 ビットに直したもの)。
    #[save(6)]
    queue: VecDeque<u8>,
    /// 溜まったフレームの数。
    #[save(7)]
    queued: u32,
    /// 貸してあるフレームの数。
    #[save(8)]
    lent: Option<u32>,
    /// 鳴っていれば、取り終えた格子の境の数。
    #[save(9)]
    running: Option<u64>,
}

impl Stream {
    /// 何も溜まっていない、止まっている流れ。
    ///
    /// # 契約
    /// - 後: `area` の空の区画の流れ @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub const fn new(sample: Sample, area: Area) -> Stream {
        let Area { frames, base } = area;
        Stream { sample, frames, base, render: None, refused_again: false, queue: VecDeque::new(), queued: 0, lent: None, running: None }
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
    /// - 後: 鳴っていれば、過ぎた格子の境ごとに 480 フレームを取る ([`taken`]) @test(the_device_takes_a_period_at_each_grid_line)
    #[flux_rs::spec(fn(&mut Self, Instant) -> Option<Vec<u8>>)]
    pub fn settle(&mut self, now: Instant) -> Option<Vec<u8>> {
        let from = self.running?;
        let line = grid(now);
        self.running = Some(line);
        let count = taken(self.queued, line.saturating_sub(from));
        if count == 0 {
            return None;
        }
        self.queued = self.queued.saturating_sub(count);
        let bytes = host_len(count).saturating_mul(KEPT_FRAME).min(self.queue.len());
        Some(self.queue.drain(..bytes).collect())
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
        true
    }

    /// 止める (溜まりは残る)。
    ///
    /// # 契約
    /// - 後: 鳴っていたなら真 @test(the_device_takes_a_period_at_each_grid_line)
    pub const fn stop(&mut self) -> bool {
        self.running.take().is_some()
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

    /// 返されたフレームを溜まりの終わりに足す。`bytes` が `None` なら無音の `frames` フレーム。
    ///
    /// # 契約
    /// - 前: `frames` は [`Stream::finish`] が受け取った数で、`bytes` があればその数のフレームの中身 @caller
    /// - 後: 溜まりが `frames` フレーム増える @test(a_returned_part_is_queued_and_ends_the_loan)
    #[flux_rs::spec(fn(&mut Self, u32, Option<&[u8]>))]
    pub fn append(&mut self, frames: u32, bytes: Option<&[u8]>) {
        self.queued = self.queued.saturating_add(frames);
        if let Some(bytes) = bytes {
            self.queue.extend(self.sample.sixteen(bytes));
        } else {
            let silent = host_len(frames).saturating_mul(KEPT_FRAME);
            self.queue.extend(core::iter::repeat_n(0u8, silent));
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use kome::Instant;

    use super::{Area, Lent, Returned, Stream};
    use crate::wasapi::format::Sample;
    use proptest::prelude::*;

    const fn millis(count: u64) -> Instant {
        Instant::from_nanos(count.wrapping_mul(1_000_000))
    }

    fn filled(frames: u32) -> Stream {
        let mut stream = Stream::new(Sample::Float, Area { frames: 4800, base: 0x1000 });
        assert_eq!(stream.borrow(frames), Lent::Whole);
        assert_eq!(stream.finish(frames, true), Returned::Taken(frames));
        stream.append(frames, None);
        stream
    }

    /// 装置は全体の 10 ミリ秒の格子の境ごとに 480 フレームを取り、空になっても動き続け、止めると溜まりが残る。
    #[test]
    fn the_device_takes_a_period_at_each_grid_line() {
        let mut stream = filled(1000);
        assert_eq!(stream.settle(millis(50)), None);
        assert!(!stream.stop());
        assert!(stream.start(millis(57)) && !stream.start(millis(57)) && stream.is_running());
        assert_eq!(stream.settle(millis(59)), None);
        assert_eq!(stream.settle(millis(60)).map(|bytes| bytes.len()), Some(480 * 4));
        assert_eq!(stream.queued(), 520);
        assert_eq!(stream.settle(millis(99)).map(|bytes| bytes.len()), Some(520 * 4));
        assert_eq!((stream.queued(), stream.settle(millis(500))), (0, None));
        stream.append(700, None);
        assert_eq!(stream.settle(millis(505)), None);
        assert!(stream.stop());
        assert_eq!((stream.settle(millis(900)), stream.queued(), stream.is_running()), (None, 700, false));
        stream.clear();
        assert_eq!(stream.queued(), 0);
    }

    /// 借りた数より少なく返すと、返した分だけが溜まり、貸し借りが終わる。
    #[test]
    fn a_returned_part_is_queued_and_ends_the_loan() {
        let mut stream = filled(4000);
        assert_eq!(stream.borrow(801), Lent::TooMany);
        assert_eq!(stream.borrow(800), Lent::Whole);
        assert!(stream.is_lent());
        assert_eq!(stream.borrow(1), Lent::Already);
        assert_eq!(stream.finish(801, true), Returned::TooMany);
        assert_eq!(stream.finish(1, true), Returned::Taken(1));
        stream.append(1, Some(&[0, 0, 0, 0x3F, 0, 0, 0, 0xBF]));
        assert!(!stream.is_lent());
        assert_eq!((stream.queued(), stream.finish(1, false)), (4001, Returned::NotLent));
        assert_eq!(stream.queue.iter().rev().take(4).copied().collect::<Vec<u8>>(), [0xC0, 0, 0x40, 0]);
    }

    proptest! {
        /// どんな順の操作でも、溜まりは区画を越えず、溜まりのバイトの数はフレームの数の 4 倍。
        #[test]
        fn the_queue_stays_within_the_buffer(steps in proptest::collection::vec((0_u8..6, 0_u32..6000, 0_u64..100), 0..64)) {
            let mut stream = Stream::new(Sample::Sixteen, Area { frames: 4800, base: 0 });
            let mut time = 0_u64;
            for (step, frames, passed) in steps {
                time = time.saturating_add(passed);
                match step {
                    0 => {
                        let _ = stream.borrow(frames);
                    }
                    1 => {
                        if let Returned::Taken(taken) = stream.finish(frames, true) {
                            stream.append(taken, None);
                        }
                    }
                    2 => {
                        let _ = stream.start(millis(time));
                    }
                    3 => {
                        let _ = stream.stop();
                    }
                    4 => {
                        let before = stream.queued();
                        let taken = stream.settle(millis(time)).map_or(0, |bytes| bytes.len());
                        prop_assert_eq!(taken, host(before.saturating_sub(stream.queued())));
                    }
                    _ => stream.clear(),
                }
                prop_assert!(stream.queued() <= 4800);
                prop_assert_eq!(stream.queue.len(), host(stream.queued()));
            }
        }
    }

    /// `frames` フレームの溜まりのバイトの数。
    fn host(frames: u32) -> usize {
        sake_num::host_len(frames).saturating_mul(4)
    }
}
