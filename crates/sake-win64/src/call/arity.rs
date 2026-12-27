//! 関数の引数の数と呼び方ごとの語の数、可変長引数の列の番地。

use super::Form;

/// 関数の引数の数。64 ビットの整数の引数は stdcall では二語、x64 では一つのスロットなので、二つは別に持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arity {
    /// stdcall で呼び出し先が捨てる 4 バイトの数。
    pub stack: u8,
    /// x64 の呼び出しのスロットの数。
    pub slots: u8,
}

impl Form {
    /// `arity` の数の引数を持つ関数を、この並べ方で呼ぶときの語の数。
    ///
    /// # 契約
    /// - 後: stdcall なら `stack`、スロットならスロットごとに二語 @test(sake-win64::call tests::slots_survive_the_flat_stack)
    #[must_use]
    pub const fn words(self, Arity { stack, slots }: Arity) -> u8 {
        match self {
            Form::Stdcall => stack,
            Form::Slots => slots.saturating_mul(2),
        }
    }
}

/// 呼び出し元の置き場が `home` から始まるときの、`at` 番の引数の置き場所。置き場の先にはスタックの引数が続き、引数は一つ 8 バイト。
///
/// # 契約
/// - 後: `home` から `at` 個の 8 バイトの先 @test(sake-win64::call arity::tests::arguments_are_eight_bytes_apart)
#[must_use]
pub fn listed_at(home: u32, at: u8) -> u64 {
    u64::from(home).saturating_add(u64::from(at).saturating_mul(8))
}

#[cfg(test)]
mod tests {
    proptest::proptest! {
        #[test]
        fn arguments_are_eight_bytes_apart(home in 0_u32..0x8000_0000, at in 0_u8..64) {
            let next = at.saturating_add(1);
            proptest::prop_assert_eq!(super::listed_at(home, next).checked_sub(super::listed_at(home, at)), Some(8));
            proptest::prop_assert_eq!(super::listed_at(home, 0), u64::from(home));
        }
    }
}
