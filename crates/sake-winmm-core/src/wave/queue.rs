//! 仮想の出力装置: 送られたバッファの列を、仮想の時計に沿ってサンプリング周波数で消費する。
//!
//! 位置 (消費したバイト数) は、鳴っている間は「鳴り始めた時刻からの経過 × 周波数」の整数の
//! フレーム、列が空になれば (underrun) 送ったバイト数で止まり、一時停止の間は止まる。
//! バッファは、その終わりまで消費されて、繰り返しで戻らないと決まった時刻に返る (送った順)。繰り返し
//! (WHDR_BEGINLOOP・WHDR_ENDLOOP) の鳴らす順は [`schedule`]。ゲストのメモリには触れない。

pub mod schedule;

use kome::Instant;
use sake_save::Save;
use smallvec::SmallVec;

use self::schedule::Schedule;
pub use self::schedule::Looping;
use super::pcm::Pcm;

/// 繰り返しの終わりで戻るかを決めるのは、鳴らす位置がそこへ届くこの時間だけ前 (Windows は装置へ先に
/// 取り込む。guest/waveloop.golden)。
const LEAD_NANOS: u64 = 80_000_000;

/// 列へ足すバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// WAVEHDR のアドレス。
    pub header: u32,
    /// サンプルのアドレス。
    pub data: u32,
    /// サンプルのバイト数。
    pub len: u32,
    /// 繰り返しの指定。
    pub looping: Looping,
}

/// 時計の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Clock {
    /// 鳴っている。`anchor` の時刻に位置 `base` だった。
    Playing {
        /// 鳴り始めた時刻。
        anchor: Instant,
        /// そのときの位置。
        base: u64,
    },
    /// 列が空で止まっている (位置 `at`)。
    Starved {
        /// 位置。
        at: u64,
    },
    /// 一時停止 (位置 `at`)。
    Paused {
        /// 位置。
        at: u64,
    },
}

/// 鳴らした区間の並び (一度の前進で鳴らすのはほとんどが二つまで)。
pub type Played = SmallVec<[(u32, u32); 2]>;
/// 返るバッファの並び (WAVEHDR のアドレス)。
pub type Headers = SmallVec<[u32; 4]>;

/// 進めた結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// 鳴らした区間: (サンプルのアドレス、長さ)。鳴らした順。
    pub played: Played,
    /// 返るバッファ (WAVEHDR のアドレス)。送った順。
    pub done: Headers,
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
    pcm: Pcm,
    clock: Clock,
    /// 送ったバッファと、鳴らす順に並べた区間。
    schedule: Schedule,
    /// ホストへ渡した位置。
    reported: u64,
    /// 鳴っている間に送った量を鳴らし終えて止まった回数 (プロファイラーの音の止まり)。
    starved: u64,
}

impl Device {
    /// 開いたばかりの装置 (位置 0、鳴らすものが無い)。
    ///
    /// # 契約
    /// - 後: 位置 0 で止まり、列が空の装置 @test(the_device_follows_the_clock)
    #[must_use]
    pub const fn new(pcm: Pcm) -> Self {
        Device { pcm, clock: Clock::Starved { at: 0 }, schedule: Schedule::new(), reported: 0, starved: 0 }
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
        !self.schedule.is_empty()
    }

    /// `header` が列にあるか。
    ///
    /// # 契約
    /// - 後: `header` が列にあるか @test(the_device_follows_the_clock)
    #[must_use]
    pub fn queued(&self, header: u32) -> bool {
        self.schedule.holds(header)
    }

    /// 時刻 `now` の位置。
    ///
    /// # 契約
    /// - 後: 鳴っていれば、基の位置に経った時間の整数のフレームを足し、並べた量で止めた位置。止まっていれば止めた位置 @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    pub fn position(&self, now: Instant) -> u64 {
        self.reached(now).min(self.schedule.end())
    }

    /// 時刻 `now` に時計の指す位置 (並べた量で止める前)。
    fn reached(&self, now: Instant) -> u64 {
        match self.clock {
            Clock::Playing { anchor, base } => {
                let elapsed = now.nanos().saturating_sub(anchor.nanos());
                base.saturating_add(self.pcm.bytes_in(elapsed))
            }
            Clock::Starved { at } | Clock::Paused { at } => at,
        }
    }

    /// 装置が時刻 `now` までに取り込む分を並べ、鳴らすものが無くて止まっていて続きが並べば鳴り始める。
    /// 一時停止の間は先を取り込まない。
    fn take_ahead(&mut self, now: Instant) {
        let lead = match self.clock {
            Clock::Paused { .. } => 0,
            Clock::Playing { .. } | Clock::Starved { .. } => self.pcm.bytes_in(LEAD_NANOS),
        };
        let ahead = self.reached(now).saturating_add(lead);
        self.schedule.extend(ahead);
        if let Clock::Starved { at } = self.clock
            && self.schedule.end() > at
        {
            self.clock = Clock::Playing { anchor: now, base: at };
        }
    }

    /// 時刻 `now` まで進める: 鳴らした区間と返るバッファと、進めた印。列が空になれば止まる。
    ///
    /// # 契約
    /// - 後: `now` の位置まで、まだ知らせていない鳴らした区間を鳴らした順に返し、鳴らし終えて繰り返しで戻らないバッファを列から外して返す。並べた量まで鳴らし終えれば止まり、止まった回数を一つ数える @test(the_device_follows_the_clock) @test(the_device_counts_each_time_it_runs_dry) @test(loops_play_in_the_order_of_the_model)
    /// - 順序: 鳴らした区間を集めてから、終えたバッファを列の頭から外す @test(the_device_follows_the_clock)
    pub fn advance(&mut self, now: Instant) -> (Progress, Settled) {
        self.take_ahead(now);
        let position = self.position(now);
        let played = self.schedule.played(self.reported, position);
        self.reported = self.reported.max(position);
        let done = self.schedule.returned(position);
        if let Clock::Playing { .. } = self.clock
            && position >= self.schedule.end()
        {
            self.clock = Clock::Starved { at: position };
            self.starved = self.starved.saturating_add(1);
        }
        (Progress { played, done }, Settled { at: now })
    }

    /// 鳴っている間に送った量を鳴らし終えて止まった回数。
    ///
    /// # 契約
    /// - 後: [`Device::advance`] が鳴っている状態から止まった状態へ移した回数 @test(the_device_counts_each_time_it_runs_dry)
    #[must_use]
    pub const fn starved(&self) -> u64 {
        self.starved
    }

    /// バッファを列の終わりへ足す (先に [`Device::advance`] で進めた印を渡す)。
    /// 空で止まっていたなら、今から鳴り始める。
    ///
    /// # 契約
    /// - 前: [`Device::advance`] で進めてある @type
    /// - 後: バッファを列の終わりへ足す。鳴らすものが無くて止まっていて続きが並べば `now` から鳴り始める @test(the_device_follows_the_clock)
    #[flux_rs::spec(fn(&mut Self, Buffer, Settled))]
    pub fn write(&mut self, buffer: Buffer, settled: Settled) {
        self.schedule.write(buffer);
        self.take_ahead(settled.at);
    }

    /// 今の繰り返しを、取り込んだ分の次の終わりで抜ける (先に [`Device::advance`] で進めた印を渡す)。
    /// まだ繰り返しに入っていなければ何もしない。
    ///
    /// # 契約
    /// - 前: [`Device::advance`] で進めてある @type
    /// - 後: 繰り返しの残りの回数を 0 にする @test(loops_play_in_the_order_of_the_model) @test(sake::guests waveloop::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Settled))]
    pub const fn break_loop(&mut self, _settled: Settled) {
        self.schedule.break_loop();
    }

    /// 一時停止 (先に [`Device::advance`] で進めた印を渡す)。
    ///
    /// # 契約
    /// - 前: [`Device::advance`] で進めてある @type
    /// - 後: `now` の位置で一時停止する @test(the_device_follows_the_clock)
    pub fn pause(&mut self, settled: Settled) {
        self.clock = Clock::Paused { at: self.position(settled.at) };
    }

    /// 一時停止を解く。列が空なら、送られるまで止まったまま。
    ///
    /// # 契約
    /// - 後: 一時停止なら、続きがあれば `now` から鳴り始め、無ければ止まったままにする。他は何もしない @test(the_device_follows_the_clock)
    pub fn restart(&mut self, now: Instant) {
        if let Clock::Paused { at } = self.clock {
            self.clock = Clock::Starved { at };
            self.take_ahead(now);
        }
    }

    /// 列の全てのバッファを返し、位置を 0 にする。一時停止の状態は保つ。
    ///
    /// # 契約
    /// - 後: 列の全てのバッファを列の順に返し、位置と書いた量を 0 にする。一時停止は保ち、他は止まる @test(the_device_follows_the_clock)
    pub fn reset(&mut self) -> Headers {
        let done = self.schedule.clear();
        self.clock = match self.clock {
            Clock::Paused { .. } => Clock::Paused { at: 0 },
            Clock::Playing { .. } | Clock::Starved { .. } => Clock::Starved { at: 0 },
        };
        self.reported = 0;
        done
    }

    /// 次に装置を進める時刻 (バッファが返るか、繰り返しで戻るかを決めるか、鳴らし終える)。鳴っていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 鳴っていないか列が空なら `None`
    /// - 後: 次に何かが起こる位置に時計が届く時刻 @test(the_device_follows_the_clock) @test(loops_play_in_the_order_of_the_model)
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        let Clock::Playing { anchor, base } = self.clock else { return None };
        if self.schedule.is_empty() {
            return None;
        }
        let end = self.schedule.end();
        let decision = self.schedule.undecided().then(|| end.saturating_sub(self.pcm.bytes_in(LEAD_NANOS)).saturating_add(u64::from(self.pcm.block())));
        let target = [decision, self.schedule.next_return()].into_iter().flatten().fold(end, u64::min);
        let nanos = self.pcm.nanos_for(target.saturating_sub(base));
        Some(Instant::from_nanos(anchor.nanos().saturating_add(nanos)))
    }
}

#[cfg(test)]
mod tests;
