//! WAVEHDR の dwFlags の移り方と、MMTIME の位置。

#[cfg(kani)]
mod proofs;

/// dwFlags の WHDR_DONE・WHDR_PREPARED・WHDR_BEGINLOOP・WHDR_ENDLOOP・WHDR_INQUEUE。
pub const DONE: u32 = 0x0000_0001;
/// dwFlags の WHDR_PREPARED。
pub const PREPARED: u32 = 0x0000_0002;
/// dwFlags の WHDR_BEGINLOOP。
pub const BEGIN_LOOP: u32 = 0x0000_0004;
/// dwFlags の WHDR_ENDLOOP。
pub const END_LOOP: u32 = 0x0000_0008;
/// dwFlags の WHDR_INQUEUE。
pub const IN_QUEUE: u32 = 0x0000_0010;

/// バッファの移り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// 装置から返った。
    Returned,
    /// 準備を解いた。
    Unprepared,
    /// 装置の列に足した。
    Queued,
}

impl Turn {
    /// 移った後の dwFlags。
    ///
    /// # 契約
    /// - 後: 返ったら DONE を立てて INQUEUE を下ろし、解いたら PREPARED を下ろし、足したら INQUEUE を立てて DONE を下ろす @kani(winmm_wave_header_turns)
    #[must_use]
    pub const fn flags(self, before: u32) -> u32 {
        match self {
            Turn::Returned => (before | DONE) & !IN_QUEUE,
            Turn::Unprepared => before & !PREPARED,
            Turn::Queued => (before | IN_QUEUE) & !DONE,
        }
    }
}

/// MMTIME の wType の TIME_MS・TIME_SAMPLES・TIME_BYTES。
const TIME_MS: u32 = 0x0001;
const TIME_SAMPLES: u32 = 0x0002;
const TIME_BYTES: u32 = 0x0004;

/// 装置の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// 鳴らし終えたバイトの数。
    pub bytes: u64,
    /// 一フレームのバイトの数。
    pub block: u32,
}

/// waveOutGetPosition が MMTIME に書く wType と値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// wType。
    pub kind: u32,
    /// 値の下の 32 ビット。
    pub value: u32,
}

impl Position {
    /// 頼まれた wType `kind` の読み。
    ///
    /// # 契約
    /// - 拒む: 他の単位と、大きさが 0 のフレームを数える頼みは `None`
    /// - 後: TIME_BYTES と TIME_MS は TIME_BYTES でバイトの数、TIME_SAMPLES はフレームの数。32 ビットに収まらない値は 2^32 で回る @kani(winmm_wave_position)
    #[must_use]
    pub fn read(self, kind: u32) -> Option<Reading> {
        let (kind, value) = match kind {
            // TIME_MS は、Windows 実機では wType を TIME_BYTES に書き換えてバイト数で答える (guest/audio.golden の position.ms)。
            TIME_BYTES | TIME_MS => (TIME_BYTES, self.bytes),
            TIME_SAMPLES => (TIME_SAMPLES, self.bytes.checked_div(u64::from(self.block))?),
            _ => return None,
        };
        let [b0, b1, b2, b3, ..] = value.to_le_bytes();
        Some(Reading { kind, value: u32::from_le_bytes([b0, b1, b2, b3]) })
    }
}
