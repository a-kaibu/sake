//! 固定長の入力の欄を読む。

use sake_num::{Absent, OrAbsent as _};

/// バイト列の `at` からの小さい端の 16 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
#[must_use]
pub fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<2>()).map(|chunk| u16::from_le_bytes(*chunk)).absent(Absent::PastEnd, 0)
}

/// バイト列の `at` からの小さい端の 32 ビット。足りなければ 0 (固定長の入力を読むので届かないことはない)。
#[must_use]
pub fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(|tail| tail.first_chunk::<4>()).map(|chunk| u32::from_le_bytes(*chunk)).absent(Absent::PastEnd, 0)
}

