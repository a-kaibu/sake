//! 仮想の出力装置: 送られたバッファの列を、仮想の時計に沿ってサンプリング周波数で消費する。
//!
//! 位置 (消費したバイト数) は、鳴っている間は「鳴り始めた時刻からの経過 × 周波数」の整数の
//! フレーム、列が空になれば (underrun) 送ったバイト数で止まり、一時停止の間は止まる。
//! バッファは、その終わりまで消費された時刻に返る (送った順)。ゲストのメモリには触れない。

use crate::win::cases::WinmmCase;
use std::collections::VecDeque;

use kome::Instant;

use crate::host::{SoundFormat, SoundSample};

/// 一秒のナノ秒。
const NANOS: u128 = 1_000_000_000;

/// PCM の形式 (作るときに確かめる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcm {
    rate: u32,
    channels: u16,
    sample: SoundSample,
    block: u16,
}

/// WAVEFORMATEX の拒み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// Windows が WAVERR_BADFORMAT で拒む形式。
    Bad,
    /// sake が扱わない形式。
    Unsupported(WinmmCase),
}

/// WAVE_FORMAT_PCM。
const WAVE_FORMAT_PCM: u16 = 1;

impl Pcm {
    /// WAVEFORMATEX の値から。
    ///
    /// # 契約
    /// - 拒む: PCM でない、チャンネルか周波数が 0、8・16 以外のビット数、ブロックか平均のバイト数が形式と合わなければ `Bad`。3 チャンネル以上は `Unsupported` @test(formats_are_checked)
    /// - 後: その形式 @test(formats_are_checked)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u16, u16, u32, u32, u16, u16) -> Result<Pcm, FormatError>)]
    pub fn new(tag: u16, channels: u16, rate: u32, avg: u32, block: u16, bits: u16) -> Result<Pcm, FormatError> {
        if tag != WAVE_FORMAT_PCM || channels == 0 || rate == 0 {
            return Err(FormatError::Bad);
        }
        let sample = match bits {
            8 => SoundSample::Unsigned8,
            16 => SoundSample::Signed16,
            _ => return Err(FormatError::Bad),
        };
        if channels > 2 {
            return Err(FormatError::Unsupported(WinmmCase::ThreeOrMoreChannels));
        }
        let expected = channels.checked_mul(sample.bytes()).ok_or(FormatError::Bad)?;
        if block != expected || u64::from(avg) != u64::from(rate).saturating_mul(u64::from(block)) {
            return Err(FormatError::Bad);
        }
        Ok(Pcm { rate, channels, sample, block })
    }

    /// サンプリング周波数。
    ///
    /// # 契約
    /// - 後: サンプリング周波数 @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn rate(self) -> u32 {
        self.rate
    }

    /// チャンネル数。
    ///
    /// # 契約
    /// - 後: チャンネル数 @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn channels(self) -> u16 {
        self.channels
    }

    /// 一サンプルのビット数。
    ///
    /// # 契約
    /// - 後: 一サンプルのビット数 @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn bits(self) -> u16 {
        self.sample.bytes().saturating_mul(8)
    }

    /// ホストへ渡す形式。
    ///
    /// # 契約
    /// - 後: 周波数・チャンネル数と、ビット数の表し方 @test(sake::gui gui::the_gui_scenario_matches_windows)
    #[must_use]
    pub const fn sound(self) -> SoundFormat {
        SoundFormat { rate: self.rate, channels: self.channels, sample: self.sample }
    }

    /// 一フレームのバイト数。
    ///
    /// # 契約
    /// - 後: 一フレームのバイト数 (チャンネル数 × ビット数 / 8) @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self) -> u16)]
    pub const fn block(self) -> u16 {
        self.block
    }

    /// `nanos` の間に消費するバイト数 (整数のフレーム)。
    ///
    /// # 契約
    /// - 後: `nanos` の間に鳴る整数のフレームのバイト数 (切り捨て、u64 の上限で止まる)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    pub(super) fn bytes_in(self, nanos: u64) -> u64 {
        let frames = u128::from(nanos).saturating_mul(u128::from(self.rate)) / NANOS;
        u64::try_from(frames.saturating_mul(u128::from(self.block))).unwrap_or(u64::MAX)
    }

    /// `bytes` を消費し終えるまでのナノ秒 (切り上げ)。
    ///
    /// # 契約
    /// - 後: `bytes` を鳴らし終えるまでのナノ秒 (フレームへ切り上げ、時間も切り上げ、u64 の上限で止まる)。`bytes_in` で戻せば `bytes` 以上
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    pub(super) fn nanos_for(self, bytes: u64) -> u64 {
        let frames = u128::from(bytes).div_ceil(u128::from(self.block));
        let nanos = frames.saturating_mul(NANOS).div_ceil(u128::from(self.rate));
        u64::try_from(nanos).unwrap_or(u64::MAX)
    }
}

/// 時計の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// 列の一つのバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Queued {
    /// WAVEHDR のアドレス。
    pub header: u32,
    /// サンプルのアドレス。
    pub data: u32,
    /// 列の中の始まりの位置。
    pub start: u64,
    /// 終わりの位置。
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pcm: Pcm,
    clock: Clock,
    queue: VecDeque<Queued>,
    /// 送ったバイト数の合計 (列の終わりの位置)。
    written: u64,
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
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(Pcm) -> Device)]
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
    /// - 後: `header` が列にあるか @test(the_audio_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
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
    #[flux_rs::spec(fn(&Self, Instant) -> u64)]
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
                let offset = u32::try_from(from.saturating_sub(entry.start)).unwrap_or(u32::MAX);
                let len = u32::try_from(to.saturating_sub(from)).unwrap_or(u32::MAX);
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
    #[flux_rs::spec(fn(&Self) -> u64)]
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
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, Settled))]
    pub fn write(&mut self, header: u32, data: u32, len: u32, settled: Settled) {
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
