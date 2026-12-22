//! ADPCM の復号 (imaadp32.acm と msadp32.acm)。決まりは全て Windows 実機 (guest/acmadpcm.golden) で測った。
//!
//! ブロックの頭がチャンネルごとの始めの状態を持ち、続く 4 ビットの差分を順に足す。二つのチャンネルの標本は交互に並べる。どの計算も
//! 32 ビットで回り込み、標本は 16 ビットに収める。頭が壊れた (表に無い番号の) ブロックは [`None`]。

use super::pcm::Channels;

#[cfg(kani)]
mod proofs;

/// IMA ADPCM の歩幅。
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337,
    371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484,
    7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Microsoft ADPCM の、差分ごとの歩幅の倍率 (256 が 1 倍)。
const ADAPTS: [i32; 16] = [230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230];

/// Microsoft ADPCM の標準の係数の組 (一つ前と二つ前の標本の倍率。256 が 1 倍)。
pub(super) const PAIRS: [(i16, i16); 7] = [(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232)];

/// `value` を 16 ビットに収める。
///
/// # 契約
/// - 後: 16 ビットに表せれば同じ値、他は近い方の端 @kani(acm_adpcm_narrow)
///
/// 篩型で絞らない: 値はどの値でも (端に収める)
#[flux_rs::spec(fn(i32) -> i16)]
fn narrow(value: i32) -> i16 {
    let [low, high, _, _] = value.clamp(-32768, 32767).to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// バイトの上と下の 4 ビット。
///
/// # 契約
/// - 後: (上の 4 ビット, 下の 4 ビット) @kani(acm_adpcm_narrow)
#[flux_rs::spec(fn(u8) -> (u8{v: v <= 15}, u8{v: v <= 15}))]
const fn nibbles(byte: u8) -> (u8, u8) {
    (byte / 16, byte % 16)
}

/// IMA ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ima {
    /// 今の標本。
    level: i16,
    /// 歩幅の番号。
    index: u8,
}

impl Ima {
    /// ブロックの頭の 4 バイト `[標本の下, 標本の上, 歩幅の番号, 使わない]` から。
    ///
    /// # 契約
    /// - 拒む: 番号が歩幅の表の外なら `None`
    /// - 後: 頭の標本と番号 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 頭はどの値でも (表の外は拒む)
    #[flux_rs::spec(fn([u8; _]) -> Option<Ima>)]
    pub(super) const fn new([low, high, index, _]: [u8; 4]) -> Option<Ima> {
        if index > 88 {
            return None;
        }
        Some(Ima { level: i16::from_le_bytes([low, high]), index })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 歩幅の 1/8 と、下の 3 ビットの立つ 1・1/2・1/4 の和を、最上位が立てば引き、他は足して 16 ビットに収めた標本 @kani(acm_ima_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 差分は下の 4 ビットだけを見る
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub(super) fn next(&mut self, nibble: u8) -> i16 {
        let step = STEPS.get(usize::from(self.index)).copied().unwrap_or(0);
        let mut change = step / 8;
        if nibble & 4 != 0 {
            change = change.saturating_add(step);
        }
        if nibble & 2 != 0 {
            change = change.saturating_add(step / 2);
        }
        if nibble & 1 != 0 {
            change = change.saturating_add(step / 4);
        }
        let level = i32::from(self.level);
        self.level = narrow(if nibble & 8 != 0 { level.saturating_sub(change) } else { level.saturating_add(change) });
        let grown = match nibble & 7 {
            4 => self.index.saturating_add(2),
            5 => self.index.saturating_add(4),
            6 => self.index.saturating_add(6),
            7 => self.index.saturating_add(8),
            _ => self.index.saturating_sub(1),
        };
        self.index = if grown > 88 { 88 } else { grown };
        self.level
    }
}

/// Microsoft ADPCM の一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ms {
    /// 係数の組。
    pair: (i16, i16),
    /// 歩幅。
    delta: i32,
    /// 一つ前の標本。
    last: i16,
    /// 二つ前の標本。
    before: i16,
}

impl Ms {
    /// 頭の、係数の番号・歩幅・一つ前と二つ前の標本から。
    ///
    /// # 契約
    /// - 拒む: 係数の番号が表の外なら `None`
    /// - 後: 頭の値の状態 @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 頭はどの値でも (表の外は拒む)
    #[flux_rs::spec(fn(u8, i16, i16, i16) -> Option<Ms>)]
    pub(super) fn new(pair: u8, delta: i16, last: i16, before: i16) -> Option<Ms> {
        Some(Ms { pair: *PAIRS.get(usize::from(pair))?, delta: i32::from(delta), last, before })
    }

    /// 差分 `nibble` を足した次の標本。
    ///
    /// # 契約
    /// - 後: 前の二つの標本に係数を掛けた和の 1/256 に、符号つきの差分と歩幅の積を足して 16 ビットに収めた標本。歩幅は差分ごとの倍率を掛けた 16 以上の値になる @kani(acm_ms_steps) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 差分は下の 4 ビットだけを見る
    #[flux_rs::spec(fn(&mut Self, u8) -> i16)]
    pub(super) fn next(&mut self, nibble: u8) -> i16 {
        let code = nibble % 16;
        let signed = if code > 7 { i32::from(code).saturating_sub(16) } else { i32::from(code) };
        let (near, far) = self.pair;
        let expected = i32::from(self.last).wrapping_mul(i32::from(near)).wrapping_add(i32::from(self.before).wrapping_mul(i32::from(far))) >> 8;
        let level = narrow(expected.wrapping_add(signed.wrapping_mul(self.delta)));
        self.before = self.last;
        self.last = level;
        let adapt = ADAPTS.get(usize::from(code)).copied().unwrap_or(0);
        self.delta = (adapt.wrapping_mul(self.delta) >> 8).max(16);
        level
    }
}

/// 頭の `at` 番目のバイト。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: そのバイト @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u8>)]
fn byte(block: &[u8], at: usize) -> Option<u8> {
    block.get(at).copied()
}

/// 頭の `at` バイト目からの 16 ビットの値。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: 小さい端の順の値 @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<i16>)]
fn word(block: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes([byte(block, at)?, byte(block, at.checked_add(1)?)?]))
}

/// IMA ADPCM のブロックの標本。
///
/// # 契約
/// - 拒む: 頭が足りないか、どちらかのチャンネルの頭が壊れていれば `None`
/// - 後: 頭の標本と、差分の下の 4 ビットから順の標本。二つのチャンネルは 4 バイトずつ交互の差分を、一つずつ交互に並べる @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: ブロックはどの長さでも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[u8]) -> Option<Vec<i16>>)]
pub(super) fn ima(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
    let mut samples = Vec::with_capacity(block.len().saturating_mul(2));
    let (head, rest) = block.split_first_chunk::<4>()?;
    let mut left = Ima::new(*head)?;
    samples.push(left.level);
    match channels {
        Channels::Mono => {
            for &codes in rest {
                let (high, low) = nibbles(codes);
                samples.push(left.next(low));
                samples.push(left.next(high));
            }
        }
        Channels::Stereo => {
            let (head, rest) = rest.split_first_chunk::<4>()?;
            let mut right = Ima::new(*head)?;
            samples.push(right.level);
            for pair in rest.as_chunks::<8>().0 {
                let (lefts, rights) = pair.split_at(4);
                for (&one, &two) in lefts.iter().zip(rights) {
                    let ((left_high, left_low), (right_high, right_low)) = (nibbles(one), nibbles(two));
                    samples.push(left.next(left_low));
                    samples.push(right.next(right_low));
                    samples.push(left.next(left_high));
                    samples.push(right.next(right_high));
                }
            }
        }
    }
    Some(samples)
}

/// Microsoft ADPCM のブロックの標本。
///
/// # 契約
/// - 拒む: 頭が足りないか、どちらかのチャンネルの頭が壊れていれば `None`
/// - 後: 頭の二つ前と一つ前の標本と、差分の上の 4 ビットから順の標本。二つのチャンネルは上が左、下が右 @test(sake::guests acmadpcm::the_default_host_matches_windows)
///
/// 篩型で絞らない: ブロックはどの長さでも (足りなければ拒む)
#[flux_rs::spec(fn(Channels, &[u8]) -> Option<Vec<i16>>)]
pub(super) fn ms(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
    let mut samples = Vec::with_capacity(block.len().saturating_mul(2));
    match channels {
        Channels::Mono => {
            let mut one = Ms::new(byte(block, 0)?, word(block, 1)?, word(block, 3)?, word(block, 5)?)?;
            samples.extend([one.before, one.last]);
            for &codes in block.get(7..)? {
                let (high, low) = nibbles(codes);
                samples.push(one.next(high));
                samples.push(one.next(low));
            }
        }
        Channels::Stereo => {
            let mut left = Ms::new(byte(block, 0)?, word(block, 2)?, word(block, 6)?, word(block, 10)?)?;
            let mut right = Ms::new(byte(block, 1)?, word(block, 4)?, word(block, 8)?, word(block, 12)?)?;
            samples.extend([left.before, right.before, left.last, right.last]);
            for &codes in block.get(14..)? {
                let (high, low) = nibbles(codes);
                samples.push(left.next(high));
                samples.push(right.next(low));
            }
        }
    }
    Some(samples)
}
