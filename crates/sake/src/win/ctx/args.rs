//! 引数の並びの型と、登録の表への直し方。

use super::*;

/// 処理の関数の引数の組。
pub trait Args: Sized {
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの語の数)。
    const COUNT: usize;

    /// スタックから読んだ語の並びを組にする。
    fn from_words(words: &[u32]) -> Option<Self>;

    /// 組の中の描く先の DC ([`FromArg::drawing_dc`]) に、`recording` に入るものがあるか。
    fn any_drawing_dc(&self, _recording: &BTreeSet<u32>) -> bool {
        false
    }
}

impl Args for () {
    const COUNT: usize = 0;

    fn from_words(words: &[u32]) -> Option<Self> {
        words.is_empty().then_some(())
    }
}

/// 同じ種類の引数を並べた配列。
impl<T: Scalar, const N: usize> Args for [T; N] {
    const COUNT: usize = N;

    fn from_words(words: &[u32]) -> Option<Self> {
        let words: [u32; N] = words.try_into().ok()?;
        Some(words.map(T::from_scalar))
    }
}

/// 倍精度の数の並び。一つの数に二つの語 (下の語が先)。
impl<const N: usize> Args for [f64; N] {
    const COUNT: usize = N * 2;

    fn from_words(words: &[u32]) -> Option<Self> {
        let (pairs, []) = words.as_chunks::<2>() else { return None };
        let pairs: [[u32; 2]; N] = pairs.try_into().ok()?;
        Some(pairs.map(|[low, high]| f64::from_bits(Halves32 { low, high }.quad())))
    }
}

/// 組 `A` の後に組 `B` の続く引数。語の幅の違う引数の混ざる関数が使う (glTexGend の語二つと倍精度の数)。
#[derive(Clone, Copy, Debug)]
pub struct Then<A, B>(pub A, pub B);

impl<A: Args, B: Args> Args for Then<A, B> {
    const COUNT: usize = A::COUNT + B::COUNT;

    fn from_words(words: &[u32]) -> Option<Self> {
        let (first, second) = words.split_at_checked(A::COUNT)?;
        Some(Then(A::from_words(first)?, B::from_words(second)?))
    }

    fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
        self.0.any_drawing_dc(recording) || self.1.any_drawing_dc(recording)
    }
}

/// 長さ 1 から [`MAX_ARGS`] の組の [`Args`]。
macro_rules! tuple_args {
    ($count:literal; $($name:ident $word:ident),+) => {
        impl<$($name: FromArg),+> Args for ($($name,)+) {
            const COUNT: usize = $count;

            fn from_words(words: &[u32]) -> Option<Self> {
                let [$($word),+]: [u32; $count] = words.try_into().ok()?;
                Some(($($name::from_arg($word),)+))
            }

            fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
                let ($($word,)+) = self;
                $(
                    if let Some(dc) = $word.drawing_dc()
                        && recording.contains(&dc)
                    {
                        return true;
                    }
                )+
                false
            }
        }
    };
}

tuple_args!(1; A1 w1);

tuple_args!(2; A1 w1, A2 w2);

tuple_args!(3; A1 w1, A2 w2, A3 w3);

tuple_args!(4; A1 w1, A2 w2, A3 w3, A4 w4);

tuple_args!(5; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5);

tuple_args!(6; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6);

tuple_args!(7; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7);

tuple_args!(8; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8);

tuple_args!(9; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9);

tuple_args!(10; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10);

tuple_args!(11; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11);

tuple_args!(12; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12);

tuple_args!(13; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13);

tuple_args!(14; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14);

tuple_args!(15; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15);

tuple_args!(16; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16);

tuple_args!(17; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16, A17 w17);

tuple_args!(18; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16, A17 w17, A18 w18);

tuple_args!(19; A1 w1, A2 w2, A3 w3, A4 w4, A5 w5, A6 w6, A7 w7, A8 w8, A9 w9, A10 w10, A11 w11, A12 w12, A13 w13, A14 w14, A15 w15, A16 w16, A17 w17, A18 w18, A19 w19);

/// 処理の関数の引数の数 (表の行の `args`)。
#[must_use]
pub const fn args_of<M, H: Handle<M>>(_: &H) -> u8 {
    H::ARGS
}
