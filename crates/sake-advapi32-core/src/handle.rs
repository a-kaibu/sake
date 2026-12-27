//! CryptoAPI の提供者・鍵・ハッシュのハンドルの番号。

/// 初めのハンドル。
const FIRST: u32 = 0x00C0_0008;
/// ハンドルの間隔。
const STEP: u32 = 8;

/// `index` 番目に渡すハンドル。
///
/// # 契約
/// - 後: 番号ごとに違う 0 でない値。32 ビットに収まらなければ `None` @test(handles_are_distinct_and_never_zero)
#[must_use]
pub fn crypt_handle(index: u32) -> Option<u32> {
    index.checked_mul(STEP)?.checked_add(FIRST)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::crypt_handle;

    proptest! {
        #[test]
        fn handles_are_distinct_and_never_zero(left: u32, right: u32) {
            if let (Some(a), Some(b)) = (crypt_handle(left), crypt_handle(right)) {
                prop_assert!(a != 0 && b != 0);
                prop_assert_eq!(a == b, left == right);
            }
        }
    }
}
