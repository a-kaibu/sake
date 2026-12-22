//! PCM どうしの変換 (msacm32.dll の中の駆動部)。決まりは全て Windows 実機 (guest/acmpcm.golden) で測った。
//!
//! 標本は 16 ビットの高さで扱う。8 ビットは (値 - 128) の 256 倍で、戻すときは上の 8 ビット。二つのチャンネルを一つにするときは足して
//! 16 ビットに収め、一つを二つにするときは同じ値を並べる。周波数は間を補わず、元のフレームを繰り返すか飛ばす。どれをいくつ繰り返すかは
//! [`Pace`] の誤差で決まる。

use std::num::NonZeroU32;

#[cfg(kani)]
mod proofs;

/// 標本のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bits {
    /// 8 ビット (符号なし、128 が無音)。
    Eight,
    /// 16 ビット (符号つき)。
    Sixteen,
}

/// チャンネルの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Channels {
    /// 一つ。
    Mono,
    /// 二つ。
    Stereo,
}

impl Channels {
    /// 数。
    ///
    /// # 契約
    /// - 後: 1 か 2 @kani(acm_pcm_shapes)
    #[flux_rs::spec(fn(Self) -> u32{n: 1 <= n && n <= 2})]
    pub(super) const fn count(self) -> u32 {
        match self {
            Channels::Mono => 1,
            Channels::Stereo => 2,
        }
    }

    /// nChannels の数。
    ///
    /// # 契約
    /// - 後: [`Channels::count`] と同じ数 @kani(acm_pcm_shapes)
    #[flux_rs::spec(fn(Self) -> u16{n: 1 <= n && n <= 2})]
    pub(super) const fn number(self) -> u16 {
        match self {
            Channels::Mono => 1,
            Channels::Stereo => 2,
        }
    }
}

/// PCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pcm {
    /// チャンネル。
    pub(super) channels: Channels,
    /// 標本化周波数。
    pub(super) rate: NonZeroU32,
    /// ビット数。
    pub(super) bits: Bits,
}

impl Pcm {
    /// 一フレームのバイト数 (nBlockAlign)。
    ///
    /// # 契約
    /// - 後: チャンネルの数とビット数の積のバイト数 (1・2・4) @kani(acm_pcm_shapes)
    #[flux_rs::spec(fn(Self) -> u32{n: 1 <= n && n <= 4})]
    pub(super) const fn frame(self) -> u32 {
        match (self.channels, self.bits) {
            (Channels::Mono, Bits::Eight) => 1,
            (Channels::Mono, Bits::Sixteen) | (Channels::Stereo, Bits::Eight) => 2,
            (Channels::Stereo, Bits::Sixteen) => 4,
        }
    }
}

/// `count` フレームを周波数 `from` から `to` に直すときのフレームの数 (端数は切り上げ)。
///
/// # 契約
/// - 後: `count * to / from` の切り上げ @kani(acm_pcm_sizes) @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (64 ビットで掛ける)
#[flux_rs::spec(fn(u32, NonZeroU32, NonZeroU32) -> u64)]
const fn scaled(count: u32, from: NonZeroU32, to: NonZeroU32) -> u64 {
    wide(count).saturating_mul(wide(to.get())).div_ceil(wide(from.get()))
}

/// 32 ビットの数を 64 ビットにする。
///
/// # 契約
/// - 後: 同じ値 @kani(acm_pcm_sizes)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32) -> u64)]
const fn wide(value: u32) -> u64 {
    let [a, b, c, d] = value.to_le_bytes();
    u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0])
}

/// `from` の `bytes` バイトに当たる `to` のバイト数 (acmStreamSize と acmStreamPrepareHeader)。
///
/// # 契約
/// - 拒む: 一フレームに満たないか、答えが 32 ビットを越えれば `None`
/// - 後: 全てのフレームの数を [`scaled`] にしたバイト数 @kani(acm_pcm_sizes) @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (満たなければ拒む)
#[flux_rs::spec(fn(Pcm, Pcm, u32) -> Option<u32>)]
pub(super) fn size(from: Pcm, to: Pcm, bytes: u32) -> Option<u32> {
    let frames = bytes.checked_div(from.frame())?;
    if frames == 0 {
        return None;
    }
    u32::try_from(scaled(frames, from.rate, to.rate).checked_mul(u64::from(to.frame()))?).ok()
}

/// 周波数を直す進み方。元のフレーム一つごとに、出力に並べる数を答える。
///
/// 上げるとき (同じ周波数も) は、誤差が負になるまで並べて元の周波数ずつ引き、次のフレームで先の周波数を足す。下げるときは先の周波数を引き、
/// 負になったフレームだけを一つ並べて元の周波数を足す。誤差の始めは、大きい方の周波数の半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Pace {
    /// 元の周波数。
    from: NonZeroU32,
    /// 先の周波数。
    to: NonZeroU32,
    /// 誤差。
    error: u32,
}

impl Pace {
    /// 始め。
    ///
    /// # 契約
    /// - 後: 誤差は大きい方の周波数の半分 @kani(acm_pcm_pace) @test(sake::guests acmpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(NonZeroU32, NonZeroU32) -> Pace)]
    pub(super) const fn new(from: NonZeroU32, to: NonZeroU32) -> Pace {
        let larger = if from.get() > to.get() { from.get() } else { to.get() };
        Pace { from, to, error: larger / 2 }
    }

    /// 次の元のフレームを並べる数。
    ///
    /// # 契約
    /// - 後: 並べる数。上げるときは並べた数と元の周波数の積、下げるときは先の周波数の分だけ誤差が減り、残りは大きい方の周波数より小さい @kani(acm_pcm_pace) @test(sake::guests acmpcm::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数は周波数の比まで (誤差が決める)
    #[flux_rs::spec(fn(&mut Self) -> u32)]
    pub(super) fn repeats(&mut self) -> u32 {
        let (from, to) = (self.from.get(), self.to.get());
        if to >= from {
            // 誤差は先の周波数より小さいので、残り (誤差を元の周波数で割った余り) に、先と元の周波数の差を足す。
            let more = self.error / self.from;
            self.error = (self.error % self.from).saturating_add(to.saturating_sub(from));
            return more.saturating_add(1);
        }
        if let Some(left) = self.error.checked_sub(to) {
            self.error = left;
            return 0;
        }
        self.error = self.error.saturating_add(from.saturating_sub(to));
        1
    }
}

/// 8 ビットの標本 `value` の 16 ビットの高さ。
///
/// # 契約
/// - 後: 128 を引いた 256 倍 @kani(acm_pcm_levels) @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 標本はどの値でも (上の 8 ビットに置いて符号を返すだけ)
#[flux_rs::spec(fn(u8) -> i16)]
pub(super) const fn raised(value: u8) -> i16 {
    i16::from_be_bytes([value ^ 0x80, 0])
}

/// 16 ビットの高さ `level` の 8 ビットの標本。
///
/// # 契約
/// - 後: 上の 8 ビットに 128 を足したもの @kani(acm_pcm_levels) @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 標本はどの値でも (上の 8 ビットの符号を返すだけ)
#[flux_rs::spec(fn(i16) -> u8)]
pub(super) const fn lowered(level: i16) -> u8 {
    let [high, _] = level.to_be_bytes();
    high ^ 0x80
}

/// 元のフレーム `bytes` の、左右の高さ (一つのチャンネルなら同じ値)。
///
/// # 契約
/// - 拒む: 一フレームの長さでなければ `None`
/// - 後: 左と右 @test(sake::guests acmpcm::the_default_host_matches_windows)
#[flux_rs::spec(fn(Pcm, &[u8]) -> Option<(i16, i16)>)]
const fn levels(format: Pcm, bytes: &[u8]) -> Option<(i16, i16)> {
    Some(match (format.channels, format.bits, bytes) {
        (Channels::Mono, Bits::Eight, [one]) => (raised(*one), raised(*one)),
        (Channels::Stereo, Bits::Eight, [left, right]) => (raised(*left), raised(*right)),
        (Channels::Mono, Bits::Sixteen, [low, high]) => {
            let level = i16::from_le_bytes([*low, *high]);
            (level, level)
        }
        (Channels::Stereo, Bits::Sixteen, [a, b, c, d]) => (i16::from_le_bytes([*a, *b]), i16::from_le_bytes([*c, *d])),
        (Channels::Mono | Channels::Stereo, Bits::Eight | Bits::Sixteen, _) => return None,
    })
}

/// 高さ `level` を `bits` で足す。
///
/// # 契約
/// - 後: 8 ビットは一バイト、16 ビットは小さい端の二バイトを足す @test(sake::guests acmpcm::the_default_host_matches_windows)
/// - 変える: out
///
/// 篩型で絞らない: 高さはどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Vec<u8>, Bits, i16))]
pub(super) fn push(out: &mut Vec<u8>, bits: Bits, level: i16) {
    match bits {
        Bits::Eight => out.push(lowered(level)),
        Bits::Sixteen => out.extend(level.to_le_bytes()),
    }
}

/// 標本の並び `bytes` の高さ。
///
/// # 契約
/// - 後: 頭から順の標本の高さ。端数のバイトは使わない @test(sake::guests acmpack::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (全ての標本だけを読む)
#[flux_rs::spec(fn(Bits, &[u8]) -> Vec<i16>)]
pub(super) fn heights(bits: Bits, bytes: &[u8]) -> Vec<i16> {
    match bits {
        Bits::Eight => bytes.iter().map(|&value| raised(value)).collect(),
        Bits::Sixteen => bytes.as_chunks::<2>().0.iter().map(|&pair| i16::from_le_bytes(pair)).collect(),
    }
}

/// 変換した結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Converted {
    /// 使った元のバイト数。
    pub(super) used: u32,
    /// 書くバイト。
    pub(super) bytes: Vec<u8>,
    /// 書いたと答えるバイト数。
    pub(super) wrote: u32,
}

/// `room` バイトの出力に収まる、元のフレームの数 (出力のフレームの数を元の周波数に直し、端数を捨てる)。
///
/// # 契約
/// - 後: その数を直したフレームの数は `room` のフレームの数を越えない @kani(acm_pcm_room) @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (64 ビットで掛ける)
#[flux_rs::spec(fn(Pcm, Pcm, u32) -> u64)]
pub(super) fn fitting(from: Pcm, to: Pcm, room: u32) -> u64 {
    let frames = room.checked_div(to.frame()).unwrap_or(0);
    wide(frames).saturating_mul(wide(from.rate.get())).checked_div(wide(to.rate.get())).unwrap_or(0)
}

/// `source` を `from` から `to` に直す。出力は `room` バイトまで。
///
/// # 契約
/// - 拒む: 出力の大きさが 32 ビットを越えれば `None`
/// - 後: 使うのは収まる全てのフレーム ([`fitting`]) だけ @test(sake::guests acmpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (全てのフレームだけを読む)
#[flux_rs::spec(fn(Pcm, Pcm, &[u8], u32) -> Option<Converted>)]
pub(super) fn convert(from: Pcm, to: Pcm, source: &[u8], room: u32) -> Option<Converted> {
    let frame = crate::guest::host_len(from.frame());
    let mut left_over = fitting(from, to, room);
    let mut pace = Pace::new(from.rate, to.rate);
    let mut used = 0u32;
    let mut bytes = Vec::new();
    for raw in source.chunks_exact(frame) {
        let Some(less) = left_over.checked_sub(1) else { break };
        left_over = less;
        used = used.saturating_add(from.frame());
        let Some((left, right)) = levels(from, raw) else { continue };
        for _ in 0..pace.repeats() {
            match (from.channels, to.channels) {
                (Channels::Mono, Channels::Mono) => push(&mut bytes, to.bits, left),
                (Channels::Stereo, Channels::Mono) => push(&mut bytes, to.bits, left.saturating_add(right)),
                (Channels::Mono | Channels::Stereo, Channels::Stereo) => {
                    push(&mut bytes, to.bits, left);
                    push(&mut bytes, to.bits, right);
                }
            }
        }
    }
    let wrote = u32::try_from(bytes.len()).ok()?;
    Some(Converted { used, bytes, wrote })
}
