//! 鳴っているバッファの時と量の計算: 一秒のバイト数、進んだ量、書き込み位置、出力へ渡す区切り、通知の期限。

use sake_num::{Absent, Clamped, OrAbsent as _};

#[cfg(test)]
mod tests;

/// 一秒のバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed(pub u64);

/// ナノ秒の長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nanos(pub u64);

/// 周回も数えた、累計のバイトの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Total(pub u64);

/// 輪になったバッファの大きさ (バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring(pub u32);

/// バッファのメモリの先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory(pub u32);

/// 一つの値の器のビットの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Depth(pub u16);

/// WAVEFORMATEX の、形の合い方を見る欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// チャンネルの数。
    pub channels: u16,
    /// 一つの値の器のビットの数。
    pub bits: u16,
    /// 一秒のフレームの数。
    pub rate: u32,
    /// フレームのバイト数。
    pub align: u16,
    /// 一秒のバイト数の欄。
    pub average: u32,
}

impl Speed {
    /// 周波数とフレームの大きさの積。
    #[must_use]
    pub fn of(frequency: u32, align: u16) -> Self {
        Self(u64::from(frequency).saturating_mul(u64::from(align)))
    }

    /// 長さ `elapsed` の間に進むバイト数 (切り捨て)。
    #[must_use]
    pub fn advanced(self, elapsed: Nanos) -> u64 {
        let scaled = u128::from(elapsed.0).saturating_mul(u128::from(self.0));
        u64::clamped(scaled.checked_div(1_000_000_000).absent(Absent::DividedByZero, 0))
    }

    /// `bytes` を鳴らす長さ (切り上げ)。一秒のバイト数が 0 なら、いつまでも鳴り終わらない。
    #[must_use]
    pub fn needs(self, bytes: u64) -> Nanos {
        if self.0 == 0 {
            return Nanos(u64::MAX);
        }
        Nanos(u64::clamped(u128::from(bytes).saturating_mul(1_000_000_000).div_ceil(u128::from(self.0))))
    }
}

impl Total {
    /// 起点 `base` から `advanced` 進んだ後の累計。
    #[must_use]
    pub fn from_base(base: u32, advanced: u64) -> Self {
        Self(u64::from(base).saturating_add(advanced))
    }

    /// 区切り `count` を渡した後の累計。
    #[must_use]
    pub fn passed(self, count: u32) -> Self {
        Self(self.0.saturating_add(u64::from(count)))
    }
}

/// 前の走査で進んでいた量 `before` から今の量 `now` までに進んだ量。
#[must_use]
pub const fn since(now: Total, before: Total) -> u64 {
    now.0.saturating_sub(before.0)
}

impl Ring {
    /// 鳴っている間の書き込み位置: 再生位置の 10 ミリ秒先を回す。
    #[must_use]
    pub fn write_position(self, position: u32, speed: Speed) -> u32 {
        let spare = u32::clamped(speed.0 / 100);
        position.saturating_add(spare).checked_rem(self.0).absent(Absent::DividedByZero, 0)
    }

    /// 出力へ渡し終える累計の位置と、自然に終わったか。ループでなく累計が終わりに着けば、終わりまで。他はフレームの境まで。
    #[must_use]
    pub fn until(self, total: Total, align: u16, looping: bool) -> (Total, bool) {
        let size = u64::from(self.0);
        if !looping && total.0 >= size {
            return (Total(size), true);
        }
        (Total(total.0.saturating_sub(total.0.checked_rem(u64::from(align)).absent(Absent::DividedByZero, 0))), false)
    }

    /// 次に渡す区切り: バッファの中の位置と長さ。累計 `sent` から `until` へ向けて、折り返しで切る。大きさ 0 は `None`。
    #[must_use]
    pub fn chunk(self, sent: Total, until: Total) -> Option<(u32, u32)> {
        let size = u64::from(self.0);
        let offset = sent.0.checked_rem(size)?;
        let count = until.0.saturating_sub(sent.0).min(size.saturating_sub(offset));
        Some((u32::clamped(offset), u32::clamped(count)))
    }

    /// 位置 `at` から終わりまでの量。
    #[must_use]
    pub const fn tail(self, at: u32) -> u32 {
        self.0.saturating_sub(at)
    }
}

impl Nanos {
    /// 錨の時刻 `anchor` からこの時刻までの長さ。錨が後なら 0。
    #[must_use]
    pub const fn since(self, anchor: Self) -> Self {
        Self(self.0.saturating_sub(anchor.0))
    }

    /// 時刻 `now` ナノ秒のこの長さの後。表せなければ `None`。
    #[must_use]
    pub const fn after(self, now: u64) -> Option<u64> {
        now.checked_add(self.0)
    }
}

impl Memory {
    /// 先頭から `offset` の番地。
    #[must_use]
    pub const fn address(self, offset: u32) -> u32 {
        self.0.wrapping_add(offset)
    }

    /// 番地 `at` の先頭からの位置。
    #[must_use]
    pub const fn offset(self, at: u32) -> u32 {
        at.wrapping_sub(self.0)
    }
}

/// 通知の表 (位置と合図の組) の `count` 組のバイト数。表せなければ `None`。
#[must_use]
pub const fn notes_len(count: u32) -> Option<u32> {
    count.checked_mul(8)
}

/// PCM のフレームの大きさ: チャンネルごとの器の和。
#[must_use]
pub const fn frame_size(channels: u16, depth: Depth) -> u16 {
    channels.saturating_mul(depth.0 >> 3)
}

impl Shape {
    /// フレームと平均が、チャンネル・ビット・周波数に合うか。
    #[must_use]
    pub fn framed(self) -> bool {
        u32::from(self.align) == u32::from(self.channels).saturating_mul(u32::from(self.bits >> 3)) && u64::from(self.average) == u64::from(self.rate).saturating_mul(u64::from(self.align))
    }
}

/// 一秒のバイト数を WAVEFORMATEX の欄に入る幅で。
#[must_use]
pub fn average(rate: u32, align: u16) -> u32 {
    rate.saturating_mul(u32::from(align))
}
