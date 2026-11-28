//! 仮想の出力装置: 送られたバッファの列を、仮想の時計に沿ってサンプリング周波数で消費する。
//!
//! 位置 (消費したバイト数) は、鳴っている間は「鳴り始めた時刻からの経過 × 周波数」の整数の
//! フレーム、列が空になれば (underrun) 送ったバイト数で止まり、一時停止の間は止まる。
//! バッファは、その終わりまで消費された時刻に返る (送った順)。ゲストのメモリには触れない。

use std::collections::VecDeque;

use kome::Instant;

/// 一秒のナノ秒。
const NANOS: u128 = 1_000_000_000;

/// PCM の形式 (作るときに確かめる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcm {
    rate: u32,
    channels: u16,
    bits: u16,
    block: u16,
}

/// WAVEFORMATEX の拒み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// Windows が WAVERR_BADFORMAT で拒む形式。
    Bad,
    /// sake が扱わない形式。
    Unsupported(&'static str),
}

/// WAVE_FORMAT_PCM。
const WAVE_FORMAT_PCM: u16 = 1;

impl Pcm {
    /// WAVEFORMATEX の値から。
    pub fn new(tag: u16, channels: u16, rate: u32, avg: u32, block: u16, bits: u16) -> Result<Pcm, FormatError> {
        if tag != WAVE_FORMAT_PCM || channels == 0 || rate == 0 || !matches!(bits, 8 | 16) {
            return Err(FormatError::Bad);
        }
        if channels > 2 {
            return Err(FormatError::Unsupported("3 チャンネル以上"));
        }
        let expected = channels.checked_mul(bits / 8).ok_or(FormatError::Bad)?;
        if block != expected || u64::from(avg) != u64::from(rate).saturating_mul(u64::from(block)) {
            return Err(FormatError::Bad);
        }
        Ok(Pcm { rate, channels, bits, block })
    }

    /// サンプリング周波数。
    #[must_use]
    pub const fn rate(self) -> u32 {
        self.rate
    }

    /// チャンネル数。
    #[must_use]
    pub const fn channels(self) -> u16 {
        self.channels
    }

    /// 一サンプルのビット数。
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.bits
    }

    /// 一フレームのバイト数。
    #[must_use]
    pub const fn block(self) -> u16 {
        self.block
    }

    /// `nanos` の間に消費するバイト数 (整数のフレーム)。
    fn bytes_in(self, nanos: u64) -> u64 {
        let frames = u128::from(nanos).saturating_mul(u128::from(self.rate)) / NANOS;
        u64::try_from(frames.saturating_mul(u128::from(self.block))).unwrap_or(u64::MAX)
    }

    /// `bytes` を消費し終えるまでのナノ秒 (切り上げ)。
    fn nanos_for(self, bytes: u64) -> u64 {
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
}

impl Device {
    /// 開いたばかりの装置 (位置 0、鳴らすものが無い)。
    #[must_use]
    pub fn new(pcm: Pcm) -> Device {
        Device { pcm, clock: Clock::Starved { at: 0 }, queue: VecDeque::new(), written: 0, reported: 0 }
    }

    /// 形式。
    #[must_use]
    pub const fn pcm(&self) -> Pcm {
        self.pcm
    }

    /// 時計の状態。
    #[must_use]
    pub const fn clock(&self) -> Clock {
        self.clock
    }

    /// 列に残っているバッファがあるか。
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    /// `header` が列にあるか。
    #[must_use]
    pub fn queued(&self, header: u32) -> bool {
        self.queue.iter().any(|entry| entry.header == header)
    }

    /// 時刻 `now` の位置。
    #[must_use]
    pub fn position(&self, now: Instant) -> u64 {
        match self.clock {
            Clock::Playing { anchor, base } => {
                let elapsed = now.nanos().saturating_sub(anchor.nanos());
                base.saturating_add(self.pcm.bytes_in(elapsed)).min(self.written)
            }
            Clock::Starved { at } | Clock::Paused { at } => at,
        }
    }

    /// 時刻 `now` まで進める: 鳴らした区間と返るバッファ。列が空になれば止まる。
    pub fn advance(&mut self, now: Instant) -> Progress {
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
        }
        progress
    }

    /// バッファを列の終わりへ足す (先に [`Device::advance`] で `now` まで進めておく)。
    /// 空で止まっていたなら、今から鳴り始める。
    pub fn write(&mut self, header: u32, data: u32, len: u32, now: Instant) {
        let start = self.written;
        self.written = start.saturating_add(u64::from(len));
        self.queue.push_back(Queued { header, data, start, end: self.written });
        if let Clock::Starved { at } = self.clock
            && self.written > at
        {
            self.clock = Clock::Playing { anchor: now, base: at };
        }
    }

    /// 一時停止 (先に `now` まで進めておく)。
    pub fn pause(&mut self, now: Instant) {
        self.clock = Clock::Paused { at: self.position(now) };
    }

    /// 一時停止を解く。列が空なら、送られるまで止まったまま。
    pub fn restart(&mut self, now: Instant) {
        if let Clock::Paused { at } = self.clock {
            self.clock = if self.written > at { Clock::Playing { anchor: now, base: at } } else { Clock::Starved { at } };
        }
    }

    /// 列の全てのバッファを返し、位置を 0 にする。一時停止の状態は保つ。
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
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        let Clock::Playing { anchor, base } = self.clock else { return None };
        let head = self.queue.front()?;
        let nanos = self.pcm.nanos_for(head.end.saturating_sub(base));
        Some(Instant::from_nanos(anchor.nanos().saturating_add(nanos)))
    }
}
