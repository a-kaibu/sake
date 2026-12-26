//! `sched_getaffinity`・`sched_setaffinity` の判断。CPU は一つ (番号 0)。

use crate::errno::Errno;

/// カーネルの CPU の集まりのバイト数 (64 ビットのカーネルの long 一つ)。
const MASK: usize = 8;
/// CPU の集まり。番号 0 だけ。
const PRESENT: [u8; MASK] = [1, 0, 0, 0, 0, 0, 0, 0];

/// 長さ `length` の場所へ `sched_getaffinity` が書く内容。`word` はゲストの long のバイト数。
///
/// # 契約
/// - 拒む: 0 か long の倍数でない長さなら EINVAL
/// - 後: CPU 0 だけの集まりの、長さと 8 の小さい方まで @test(sake-linux-core affinity::tests::the_mask_is_the_one_processor)
pub fn told(length: u32, word: u32) -> Result<&'static [u8], Errno> {
    if length == 0 || length.checked_rem(word) != Some(0) {
        return Err(Errno::Invalid);
    }
    let length = usize::try_from(length).map_or(MASK, |length| length.min(MASK));
    PRESENT.get(..length).ok_or(Errno::Invalid)
}

/// `sched_setaffinity` の集まり `mask` (短ければ残りは 0) を受けるか。
///
/// # 契約
/// - 拒む: CPU 0 が無ければ EINVAL
/// - 後: CPU 0 があれば成功 @test(sake-linux-core affinity::tests::a_usable_mask_names_the_processor)
pub fn accepted(mask: &[u8]) -> Result<(), Errno> {
    match mask.first() {
        Some(first) if first & 1 == 1 => Ok(()),
        Some(_) | None => Err(Errno::Invalid),
    }
}

#[cfg(test)]
mod tests;
