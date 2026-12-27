//! ADPCM のブロックを復号する。

use crate::pcm::Channels;
use super::*;

/// 頭の `at` 番目のバイト。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: そのバイト @test(sake::guests acmadpcm::the_default_host_matches_windows)
pub(super) fn byte(block: &[u8], at: usize) -> Option<u8> {
    block.get(at).copied()
}

/// 頭の `at` バイト目からの 16 ビットの値。
///
/// # 契約
/// - 拒む: ブロックの外なら `None`
/// - 後: 小さい端の順の値 @test(sake::guests acmadpcm::the_default_host_matches_windows)
pub(super) fn word(block: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes([byte(block, at)?, byte(block, at.checked_add(1)?)?]))
}

/// IMA ADPCM のブロックの標本。
///
/// # 契約
/// - 拒む: 頭が足りないか、どちらかのチャンネルの頭が壊れていれば `None`
/// - 後: 頭の標本と、差分の下の 4 ビットから順の標本。二つのチャンネルは 4 バイトずつ交互の差分を、一つずつ交互に並べる @test(sake::guests acmadpcm::the_default_host_matches_windows)
#[must_use]
pub fn ima(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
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
#[must_use]
pub fn ms(channels: Channels, block: &[u8]) -> Option<Vec<i16>> {
    let mut samples = Vec::with_capacity(block.len().saturating_mul(2));
    match channels {
        Channels::Mono => {
            let mut one = Ms::new(Start { pair: byte(block, 0)?, delta: word(block, 1)?, last: word(block, 3)?, before: word(block, 5)? })?;
            samples.extend([one.before, one.last]);
            for &codes in block.get(7..)? {
                let (high, low) = nibbles(codes);
                samples.push(one.next(high));
                samples.push(one.next(low));
            }
        }
        Channels::Stereo => {
            let mut left = Ms::new(Start { pair: byte(block, 0)?, delta: word(block, 2)?, last: word(block, 6)?, before: word(block, 10)? })?;
            let mut right = Ms::new(Start { pair: byte(block, 1)?, delta: word(block, 4)?, last: word(block, 8)?, before: word(block, 12)? })?;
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
