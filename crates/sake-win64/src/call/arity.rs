//! 関数の引数の数と、呼び方ごとの語の数。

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
