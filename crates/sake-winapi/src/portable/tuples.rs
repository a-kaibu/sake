//! 引数の組。

use sake_ordered::BTreeSet;

use super::{Class, Lost, Portable};
use crate::args::arg_byte;
use crate::word::Word;

#[cfg(test)]
mod tests;

/// 二語の 64 ビットの整数を、下の語 `low` と上の語 `high` からつなぐ。
const fn joined(low: u64, high: u64) -> u64 {
    (low & 0xFFFF_FFFF) | (high << 32)
}

/// 引数の組。
pub trait PortableArgs: Sized {
    /// 引数の数 (x64 のスロットの数)。
    const COUNT: usize;

    /// 32 ビットの呼び出しのスタックの語の数。表の行に書く。
    const ARGS: u8;

    /// x64 の呼び出しのスロットの数。表の行に書く。
    const WIDE_ARGS: u8;

    /// スロットの並びを組にする。数が違えば `None`、値が型に収まらなければその理由。
    fn from_slots(slots: &[u64], width: Word) -> Option<Result<Self, Lost>>;

    /// 組の中の描く先の DC に、`recording` に入るものがあるか。
    fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool;

    /// 引数ごとの読み方 (型情報の表と突き合わせる)。
    fn classes() -> Vec<Class>;
}

impl PortableArgs for () {
    const COUNT: usize = 0;
    const ARGS: u8 = 0;
    const WIDE_ARGS: u8 = 0;

    fn from_slots(slots: &[u64], _: Word) -> Option<Result<Self, Lost>> {
        slots.is_empty().then_some(Ok(()))
    }

    fn any_drawing_dc(&self, _recording: &BTreeSet<u32>) -> bool {
        false
    }

    fn classes() -> Vec<Class> {
        Vec::new()
    }
}

/// `rest` の先頭から、引数 `P` 一つの値を取る。32 ビットの呼び出しで二語の引数は、下の語が先。
fn take<P: Portable>(rest: &mut &[u64], width: Word) -> Option<u64> {
    let (&low, tail) = rest.split_first()?;
    if width == Word::Narrow && P::WORDS == 2 {
        let (&high, tail) = tail.split_first()?;
        *rest = tail;
        return Some(joined(low, high));
    }
    *rest = tail;
    Some(low)
}

/// 長さ `$count` の組の [`PortableArgs`]。
macro_rules! tuples {
    ($($count:literal; $($name:ident $slot:ident),+;)+) => {$(
        impl<$($name: Portable),+> PortableArgs for ($($name,)+) {
            const COUNT: usize = $count;
            const ARGS: u8 = arg_byte($count $(+ $name::WORDS.saturating_sub(1))+);
            const WIDE_ARGS: u8 = arg_byte($count);

            fn from_slots(slots: &[u64], width: Word) -> Option<Result<Self, Lost>> {
                let mut rest = slots;
                $(let $slot = take::<$name>(&mut rest, width)?;)+
                if !rest.is_empty() {
                    return None;
                }
                Some((|| Ok(($($name::from_slot($slot, width)?,)+)))())
            }

            fn any_drawing_dc(&self, recording: &BTreeSet<u32>) -> bool {
                let ($($slot,)+) = self;
                $(
                    if let Some(dc) = $slot.drawing_dc()
                        && recording.contains(&dc)
                    {
                        return true;
                    }
                )+
                false
            }

            fn classes() -> Vec<Class> {
                vec![$($name::CLASS),+]
            }
        }
    )+};
}

tuples! {
    1; A1 s1;
    2; A1 s1, A2 s2;
    3; A1 s1, A2 s2, A3 s3;
    4; A1 s1, A2 s2, A3 s3, A4 s4;
    5; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5;
    6; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6;
    7; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7;
    8; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8;
    9; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9;
    10; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10;
    11; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11;
    12; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12;
    13; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13;
    14; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13, A14 s14;
    15; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13, A14 s14, A15 s15;
    16; A1 s1, A2 s2, A3 s3, A4 s4, A5 s5, A6 s6, A7 s7, A8 s8, A9 s9, A10 s10, A11 s11, A12 s12, A13 s13, A14 s14, A15 s15, A16 s16;
}
