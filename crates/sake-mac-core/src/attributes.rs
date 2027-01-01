//! `pthread_attr_t` の状態 (macOS 26 Intel、kikizake の組 dynamic)。先頭から印とスタックの大きさの 8 バイトずつ。

/// `pthread_attr_init` の後の印。
const MADE: u64 = 0x5448_5441;
/// 欄のうち使う長さ。
pub const BYTES: usize = 16;
/// スタックの大きさの下限 (`PTHREAD_STACK_MIN`)。
pub const SMALLEST_STACK: u64 = 8192;
/// スタックの大きさの単位 (頁)。
const PAGE: u64 = 4096;

/// 欄に書くバイト列。
///
/// # 契約
/// - 後: [`stack_of`] が `stack` を読み戻す @test(what_is_written_is_read_back)
#[must_use]
pub fn written(stack: u64) -> [u8; BYTES] {
    let mut out = [0; BYTES];
    for (byte, value) in out.iter_mut().zip(MADE.to_le_bytes().into_iter().chain(stack.to_le_bytes())) {
        *byte = value;
    }
    out
}

/// 作った属性のスタックの大きさ。作っていない欄は `None`。
///
/// # 契約
/// - 後: [`written`] の欄だけを読む @test(what_is_written_is_read_back)
#[must_use]
pub fn stack_of(bytes: &[u8]) -> Option<u64> {
    (u64::from_le_bytes(sake_num::field(bytes, 0)) == MADE).then(|| u64::from_le_bytes(sake_num::field(bytes, 8)))
}

/// `pthread_attr_setstacksize` が受ける大きさか。
///
/// # 契約
/// - 後: 下限以上の、頁の倍数だけ受ける @test(only_whole_pages_from_the_smallest_are_stacks)
#[must_use]
pub const fn accepted(stack: u64) -> bool {
    stack >= SMALLEST_STACK && stack.is_multiple_of(PAGE)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{BYTES, accepted, stack_of, written};

    proptest! {
        #[test]
        fn what_is_written_is_read_back(stack: u64, other: [u8; BYTES]) {
            prop_assert_eq!(stack_of(&written(stack)), Some(stack));
            prop_assert_eq!(stack_of(&[0; BYTES]), None);
            prop_assume!(other.first() != written(stack).first());
            prop_assert_eq!(stack_of(&other), None);
        }

        #[test]
        fn only_whole_pages_from_the_smallest_are_stacks(size: u64) {
            prop_assert_eq!(accepted(size), size >= 8192 && size % 4096 == 0);
        }
    }
}
