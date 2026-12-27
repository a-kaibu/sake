//! 型つきの API の引数 ([`sake_winapi::args`]) と、並べて渡す値。

pub use sake_winapi::args::*;

/// 並べても取り違えにならない値 (番地にも番号にもハンドルにもならない数か、中を見ずに渡す語)。同じ種類の値の配列は、そのまま処理の関数の引数にできる。
pub trait Scalar: Sized {
    /// 語 `raw` の値。1 バイトと 2 バイトの整数は語の下の方だけを使い、上のビットは呼び出し側のごみ (stdcall)。
    fn from_scalar(raw: u32) -> Self;
}

/// 整数の [`Scalar`]。
macro_rules! whole_scalars {
    ($($number:ident [$($low:ident),+]),+) => {$(
        impl Scalar for $number {
            fn from_scalar(raw: u32) -> Self {
                let [$($low,)+ ..] = raw.to_le_bytes();
                $number::from_le_bytes([$($low),+])
            }
        }
    )+};
}

whole_scalars!(i8 [b0], u8 [b0], i16 [b0, b1], u16 [b0, b1], i32 [b0, b1, b2, b3]);

impl Scalar for f32 {
    fn from_scalar(raw: u32) -> Self {
        f32::from_bits(raw)
    }
}

impl Scalar for Shade {
    fn from_scalar(raw: u32) -> Self {
        Shade(raw)
    }
}

impl Scalar for Passed {
    fn from_scalar(raw: u32) -> Self {
        Passed(raw)
    }
}
