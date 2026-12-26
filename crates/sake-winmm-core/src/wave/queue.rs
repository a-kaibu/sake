//! 仮想の出力装置: 送られたバッファの列を、仮想の時計に沿ってサンプリング周波数で消費する。
//!
//! 位置 (消費したバイト数) は、鳴っている間は「鳴り始めた時刻からの経過 × 周波数」の整数の
//! フレーム、列が空になれば (underrun) 送ったバイト数で止まり、一時停止の間は止まる。
//! バッファは、その終わりまで消費された時刻に返る (送った順)。ゲストのメモリには触れない。

use std::collections::VecDeque;

use kome::Instant;
use sake_num::Clamped;
use sake_save::Save;

use super::pcm::Pcm;

/// 列へ足すバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// WAVEHDR のアドレス。
    pub header: u32,
    /// サンプルのアドレス。
    pub data: u32,
    /// サンプルのバイト数。
    pub len: u32,
}

/// 時計の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Clock {
    /// 鳴っている。`anchor` の時刻に位置 `base` だった。
    #[save(1)]
    Playing {
        /// 鳴り始めた時刻。
        #[save(1)]
        anchor: Instant,
        /// そのときの位置。
        #[save(2)]
        base: u64,
    },
    /// 列が空で止まっている (位置 `at`)。
    #[save(2)]
    Starved {
        /// 位置。
        #[save(1)]
        at: u64,
    },
    /// 一時停止 (位置 `at`)。
    #[save(3)]
    Paused {
        /// 位置。
        #[save(1)]
        at: u64,
    },
}

/// 列の一つのバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queued {
    /// WAVEHDR のアドレス。
    #[save(1)]
    pub header: u32,
    /// サンプルのアドレス。
    #[save(2)]
    pub data: u32,
    /// 列の中の始まりの位置。
    #[save(3)]
    pub start: u64,
    /// 終わりの位置。
    #[save(4)]
    pub end: u64,
}

/// 進めた結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// 鳴らした区間: (サンプルのアドレス、長さ)。鳴らした順。
    pub played: Vec<(u32, u32)>,
    /// 返るバッファ (WAVEHDR のアドレス)。送った順。
    pub done: Vec<u32>,
}

/// [`Device::advance`] で進めた時刻。[`Device::write`]・[`Device::pause`] はこれを受け取るので、
/// 進め忘れは型の誤りになる。装置の外では作れない。
#[derive(Debug, PartialEq, Eq)]
pub struct Settled {
    at: Instant,
}

impl Settled {
    /// # 契約
    /// - 後: 進めた時刻 @test(the_device_follows_the_clock)
    #[must_use]
    pub const fn at(&self) -> Instant {
        self.at
    }
}

/// 一つの出力装置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Device {
    #[save(1)]
    pcm: Pcm,
    #[save(2)]
    clock: Clock,
    #[save(3)]
    queue: VecDeque<Queued>,
    /// 送ったバイト数の合計 (列の終わりの位置)。
    #[save(4)]
    written: u64,
    /// ホストへ渡した位置。
    #[save(5)]
    reported: u64,
    /// 鳴っている間に送った量を鳴らし終えて止まった回数 (プロファイラーの音の止まり)。
    #[save(6)]
    starved: u64,
}

impl Device {
    /// 開いたばかりの装置 (位置 0、鳴らすものが無い)。
    ///
    /// # 契約
    /// - 後: 位置 0 で止まり、列が空の装置 @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    pub const fn new(pcm: Pcm) -> Self {
        Device { pcm, clock: Clock::Starved { at: 0 }, queue: VecDeque::new(), written: 0, reported: 0, starved: 0 }
    }

    /// 形式。
    ///
    /// # 契約
    /// - 後: 開いたときの形式 @test(the_device_follows_the_clock)
    #[must_use]
    pub const fn pcm(&self) -> Pcm {
        self.pcm
    }

    /// 時計の状態。
    ///
    /// # 契約
    /// - 後: 時計の状態 (鳴っている、鳴らすものが無くて止まった、一時停止) @test(the_device_follows_the_clock)
    #[must_use]
    pub const fn clock(&self) -> Clock {
        self.clock
    }

    /// 列に残っているバッファがあるか。
    ///
    /// # 契約
    /// - 後: 列に返っていないバッファがあるか @test(the_device_follows_the_clock)
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    /// `header` が列にあるか。
    ///
    /// # 契約
    /// - 後: `header` が列にあるか @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn queued(&self, header: u32) -> bool {
        self.queue.iter().any(|entry| entry.header == header)
    }

    /// 時刻 `now` の位置。
    ///
    /// # 契約
    /// - 後: 鳴っていれば、基の位置に経った時間の整数のフレームを足し、書いた量で止めた位置。止まっていれば止めた位置 @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn position(&self, now: Instant) -> u64 {
        match self.clock {
            Clock::Playing { anchor, base } => {
                let elapsed = now.nanos().saturating_sub(anchor.nanos());
                base.saturating_add(self.pcm.bytes_in(elapsed)).min(self.written)
            }
            Clock::Starved { at } | Clock::Paused { at } => at,
        }
    }

    /// 時刻 `now` まで進める: 鳴らした区間と返るバッファと、進めた印。列が空になれば止まる。
    ///
    /// # 契約
    /// - 後: `now` の位置まで、まだ知らせていない鳴らした区間を列の順に返し、鳴らし終えたバッファを列から外して返す。書いた量まで鳴らし終えれば止まり、止まった回数を一つ数える @test(the_device_follows_the_clock) @test(the_device_counts_each_time_it_runs_dry)
    /// - 変える: self.clock, self.queue, self.reported, self.starved
    /// - 順序: 鳴らした区間を集めてから、終えたバッファを列の頭から外す @test(the_device_follows_the_clock)
    pub fn advance(&mut self, now: Instant) -> (Progress, Settled) {
        let position = self.position(now);
        let mut progress = Progress::default();
        for entry in &self.queue {
            let from = entry.start.max(self.reported);
            let to = entry.end.min(position);
            if from < to {
                let offset = u32::clamped(from.saturating_sub(entry.start));
                let len = u32::clamped(to.saturating_sub(from));
                progress.played.push((entry.data.wrapping_add(offset), len));
            }
        }
        self.reported = self.reported.max(position);
        while let Some(entry) = self.queue.front().copied().filter(|entry| entry.end <= position) {
            self.queue.pop_front();
            progress.done.push(entry.header);
        }
        if let Clock::Playing { .. } = self.clock
            && position >= self.written
        {
            self.clock = Clock::Starved { at: position };
            self.starved = self.starved.saturating_add(1);
        }
        (progress, Settled { at: now })
    }

    /// 鳴っている間に送った量を鳴らし終えて止まった回数。
    ///
    /// # 契約
    /// - 後: [`Device::advance`] が鳴っている状態から止まった状態へ移した回数 @test(the_device_counts_each_time_it_runs_dry)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn starved(&self) -> u64 {
        self.starved
    }

    /// バッファを列の終わりへ足す (先に [`Device::advance`] で進めた印を渡す)。
    /// 空で止まっていたなら、今から鳴り始める。
    ///
    /// # 契約
    /// - 前: [`Device::advance`] で進めてある @type
    /// - 後: バッファを列の終わりへ足し、書いた量を伸ばす。鳴らすものが無くて止まっていたなら `now` から鳴り始める @test(the_device_follows_the_clock)
    /// - 変える: self.clock, self.queue, self.written
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Buffer, Settled))]
    pub fn write(&mut self, buffer: Buffer, settled: Settled) {
        let Buffer { header, data, len } = buffer;
        let now = settled.at;
        let start = self.written;
        self.written = start.saturating_add(u64::from(len));
        self.queue.push_back(Queued { header, data, start, end: self.written });
        if let Clock::Starved { at } = self.clock
            && self.written > at
        {
            self.clock = Clock::Playing { anchor: now, base: at };
        }
    }

    /// 一時停止 (先に [`Device::advance`] で進めた印を渡す)。
    ///
    /// # 契約
    /// - 前: [`Device::advance`] で進めてある @type
    /// - 後: `now` の位置で一時停止する @test(the_device_follows_the_clock)
    /// - 変える: self.clock
    pub fn pause(&mut self, settled: Settled) {
        self.clock = Clock::Paused { at: self.position(settled.at) };
    }

    /// 一時停止を解く。列が空なら、送られるまで止まったまま。
    ///
    /// # 契約
    /// - 後: 一時停止なら、書いた量が残っていれば `now` から鳴り始め、残っていなければ止まったままにする。他は何もしない @test(the_device_follows_the_clock)
    /// - 変える: self.clock
    pub const fn restart(&mut self, now: Instant) {
        if let Clock::Paused { at } = self.clock {
            self.clock = if self.written > at { Clock::Playing { anchor: now, base: at } } else { Clock::Starved { at } };
        }
    }

    /// 列の全てのバッファを返し、位置を 0 にする。一時停止の状態は保つ。
    ///
    /// # 契約
    /// - 後: 列の全てのバッファを列の順に返し、位置と書いた量を 0 にする。一時停止は保ち、他は止まる @test(the_device_follows_the_clock)
    /// - 変える: self.clock, self.queue, self.reported, self.written
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self) -> Vec<u32>)]
    pub fn reset(&mut self) -> Vec<u32> {
        let done = self.queue.drain(..).map(|entry| entry.header).collect();
        self.clock = match self.clock {
            Clock::Paused { .. } => Clock::Paused { at: 0 },
            Clock::Playing { .. } | Clock::Starved { .. } => Clock::Starved { at: 0 },
        };
        self.written = 0;
        self.reported = 0;
        done
    }

    /// 次にバッファが返る時刻。鳴っていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 鳴っていないか列が空なら `None`
    /// - 後: 列の頭のバッファを鳴らし終える時刻 @test(the_device_follows_the_clock)
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        let Clock::Playing { anchor, base } = self.clock else { return None };
        let head = self.queue.front()?;
        let nanos = self.pcm.nanos_for(head.end.saturating_sub(base));
        Some(Instant::from_nanos(anchor.nanos().saturating_add(nanos)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use kome::Instant;
    use proptest::prelude::*;

    use super::{Buffer, Clock, Device};
    use crate::wave::pcm::{Pcm, WaveFormat};

    #[derive(Clone, Debug)]
    enum Op {
        Write(u32),
        Advance(u64),
        Pause,
        Restart,
        Reset,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            3 => (1u32..400).prop_map(Op::Write),
            4 => (0u64..80_000_000).prop_map(Op::Advance),
            1 => Just(Op::Pause),
            1 => Just(Op::Restart),
            1 => Just(Op::Reset),
        ]
    }

    fn pcm() -> impl Strategy<Value = Pcm> {
        (prop_oneof![Just(8000u32), Just(11025), Just(22050), Just(44100), Just(48000)], 1u16..=2, prop_oneof![Just(8u16), Just(16)]).prop_map(
            |(rate, channels, bits)| {
                let block = channels.wrapping_mul(bits.wrapping_div(8));
                Pcm::new(WaveFormat { tag: 1, channels, rate, avg: rate.wrapping_mul(u32::from(block)), block, bits }).unwrap()
            },
        )
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        #[test]
        fn the_device_follows_the_clock(pcm in pcm(), ops in prop::collection::vec(op(), 1..50)) {
            let mut device = Device::new(pcm);
            let mut now = Instant::ZERO;
            let mut written: u64 = 0;
            let mut queue: VecDeque<(u32, u64)> = VecDeque::new();
            let mut next_header = 0x1000u32;
            let block = u64::from(pcm.block());
            let mut last = 0u64;
            for op in ops {
                match op {
                    Op::Write(frames) => {
                        let (_, settled) = device.advance(now);
                        let len = frames.wrapping_mul(u32::from(pcm.block()));
                        written = written.wrapping_add(u64::from(len));
                        queue.push_back((next_header, written));
                        device.write(Buffer { header: next_header, data: next_header.wrapping_mul(16), len }, settled);
                        next_header = next_header.wrapping_add(1);
                    }
                    Op::Advance(nanos) => {
                        let before = device.position(now);
                        let paused = matches!(device.clock(), Clock::Paused { .. });
                        let due = device.next_due();
                        let target = Instant::from_nanos(now.nanos().wrapping_add(nanos));
                        if let Some(due) = due.filter(|due| *due <= target && due.nanos() > now.nanos()) {
                            // 期限の 1 ns 前には先頭は返らず、期限には返る。
                            let mut probe = device.clone();
                            let (early, _) = probe.advance(Instant::from_nanos(due.nanos().wrapping_sub(1)));
                            prop_assert!(!early.done.contains(&queue[0].0));
                            let mut probe = device.clone();
                            let (on_time, _) = probe.advance(due);
                            prop_assert_eq!(on_time.done.first().copied(), Some(queue[0].0));
                        }
                        now = target;
                        let (progress, _) = device.advance(now);
                        let after = device.position(now);
                        prop_assert!(after >= before);
                        prop_assert!(after <= written);
                        prop_assert_eq!(after.checked_rem(block).unwrap(), 0);
                        if paused {
                            prop_assert_eq!(after, before);
                        }
                        let played: u64 = progress.played.iter().map(|(_, len)| u64::from(*len)).sum();
                        prop_assert_eq!(played, after.wrapping_sub(last));
                        last = after;
                        for header in progress.done {
                            let (expected, end) = queue.pop_front().unwrap();
                            prop_assert_eq!(header, expected);
                            prop_assert!(end <= after);
                        }
                        if let Some((_, end)) = queue.front() {
                            prop_assert!(*end > after);
                        } else {
                            prop_assert!(!device.busy());
                            // 空の間 (underrun) は進まない。
                            let later = device.position(Instant::from_nanos(now.nanos().wrapping_add(1_000_000_000)));
                            prop_assert_eq!(later, after);
                        }
                    }
                    Op::Pause => {
                        let (progress, settled) = device.advance(now);
                        for header in progress.done {
                            prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                        }
                        last = device.position(now);
                        prop_assert_eq!(settled.at(), now);
                        device.pause(settled);
                        prop_assert_eq!(device.position(now), last);
                    }
                    Op::Restart => {
                        let (progress, settled) = device.advance(now);
                        for header in progress.done {
                            prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                        }
                        last = device.position(now);
                        device.restart(settled.at());
                        prop_assert_eq!(device.position(now), last);
                    }
                    Op::Reset => {
                        let (progress, _) = device.advance(now);
                        for header in progress.done {
                            prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                        }
                        let returned = device.reset();
                        let expected: Vec<u32> = std::mem::take(&mut queue).into_iter().map(|(header, _)| header).collect();
                        prop_assert_eq!(returned, expected);
                        prop_assert_eq!(device.position(now), 0);
                        written = 0;
                        last = 0;
                    }
                }
                // 列にあるのは、送ってまだ返っていないバッファだけ。
                for header in 0x1000..next_header {
                    prop_assert_eq!(device.queued(header), queue.iter().any(|&(queued, _)| queued == header));
                }
            }
        }

        /// 鳴っている装置が送った量を鳴らし終えて止まるたびに、止まった回数を一つ数える (書いて・待って・
        /// 止めて・続けるのどの並びでも、鳴っている状態から止まった状態へ移った回数と同じ)。
        #[test]
        fn the_device_counts_each_time_it_runs_dry(pcm in pcm(), ops in prop::collection::vec(op(), 1..50)) {
            let mut device = Device::new(pcm);
            let mut now = Instant::ZERO;
            let mut starved = 0u64;
            for op in ops {
                if let Op::Advance(nanos) = op {
                    now = Instant::from_nanos(now.nanos().wrapping_add(nanos));
                }
                let playing = matches!(device.clock(), Clock::Playing { .. });
                let (_, settled) = device.advance(now);
                if playing && matches!(device.clock(), Clock::Starved { .. }) {
                    starved = starved.saturating_add(1);
                }
                prop_assert_eq!(device.starved(), starved);
                match op {
                    Op::Write(frames) => device.write(Buffer { header: 1, data: 0x1000, len: frames.wrapping_mul(u32::from(pcm.block())) }, settled),
                    Op::Pause => device.pause(settled),
                    Op::Restart => device.restart(settled.at()),
                    Op::Reset => {
                        device.reset();
                    }
                    Op::Advance(_) => {}
                }
            }
        }

        /// 止まらずに鳴っている間の位置は、鳴り始めてからの経過の整数のフレーム。
        #[test]
        fn playing_position_is_whole_frames_of_elapsed_time(pcm in pcm(), frames in 1u32..100_000, start in 0u64..1_000_000_000, nanos in 0u64..3_000_000_000) {
            let mut device = Device::new(pcm);
            let len = frames.wrapping_mul(u32::from(pcm.block()));
            let at = Instant::from_nanos(start);
            let (_, settled) = device.advance(at);
            device.write(Buffer { header: 1, data: 0x1000, len }, settled);
            let expected = u64::try_from(u128::from(nanos).wrapping_mul(u128::from(pcm.rate())).wrapping_div(1_000_000_000)).unwrap().wrapping_mul(u64::from(pcm.block()));
            prop_assert_eq!(device.position(Instant::from_nanos(start.wrapping_add(nanos))), expected.min(u64::from(len)));
        }
    }
}
