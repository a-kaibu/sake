//! 数と文字列の保存。
//!
//! `usize` は、並びの中の位置と数に使うものとして、64 ビットの数で書く。読むホストの幅に入らなければ拒む。

use alloc::string::String;
use alloc::vec::Vec;
use core::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64};
use crate::{Input, LoadError, Save, Writer, number};

/// 数の並び。その幅のリトルエンディアンで詰めて書く。
macro_rules! packed {
    ($type:ty) => {
        fn save_all<'a>(items: impl Iterator<Item = &'a $type>, out: &mut Writer) {
            for item in items {
                out.raw(&item.to_le_bytes());
            }
        }

        fn load_all(input: Input<'_>) -> Result<Vec<$type>, LoadError> {
            let (items, rest) = input.bytes().as_chunks();
            if rest.is_empty() { Ok(items.iter().map(|bytes| <$type>::from_le_bytes(*bytes)).collect()) } else { Err(LoadError::Malformed) }
        }
    };
}

impl Save for u64 {
    fn save(&self, out: &mut Writer) {
        out.number(*self);
    }

    fn load(input: Input<'_>) -> Result<u64, LoadError> {
        let (value, rest) = number(input.bytes())?;
        if rest.is_empty() { Ok(value) } else { Err(LoadError::Malformed) }
    }

    packed!(u64);
}

/// 他の幅の数。一つなら `$wide` と同じ形で書く。
macro_rules! numbers {
    ($($type:ty as $wide:ty),* $(,)?) => {$(
        impl Save for $type {
            fn save(&self, out: &mut Writer) {
                <$wide>::from(*self).save(out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                <$type>::try_from(<$wide>::load(input)?).map_err(|_| LoadError::Malformed)
            }

            packed!($type);
        }
    )*};
}

/// バイトは並びをまとめて写す。形は他の幅の数と同じ。
impl Save for u8 {
    fn save(&self, out: &mut Writer) {
        u64::from(*self).save(out);
    }

    fn load(input: Input<'_>) -> Result<u8, LoadError> {
        u8::try_from(u64::load(input)?).map_err(|_| LoadError::Malformed)
    }

    fn save_all<'a>(items: impl Iterator<Item = &'a u8>, out: &mut Writer) {
        for item in items {
            out.raw(&[*item]);
        }
    }

    fn save_slice(items: &[u8], out: &mut Writer) {
        out.raw(items);
    }

    fn load_all(input: Input<'_>) -> Result<Vec<u8>, LoadError> {
        Ok(input.bytes().to_vec())
    }
}

numbers!(u16 as u64, u32 as u64, i8 as i64, i16 as i64, i32 as i64);

/// 符号のある数は、0 に近いほど短くなるように符号を最下位に置く。
impl Save for i64 {
    fn save(&self, out: &mut Writer) {
        ((self << 1) ^ (self >> 63)).cast_unsigned().save(out);
    }

    fn load(input: Input<'_>) -> Result<i64, LoadError> {
        let folded = u64::load(input)?;
        Ok((folded >> 1).cast_signed() ^ (folded & 1).cast_signed().wrapping_neg())
    }

    packed!(i64);
}

/// 可変長の数は 64 ビットまでなので、いつも 16 バイトで書く (XMM のレジスタなど、ビットの並びとして使う値)。
impl Save for u128 {
    fn save(&self, out: &mut Writer) {
        out.raw(&self.to_le_bytes());
    }

    fn load(input: Input<'_>) -> Result<u128, LoadError> {
        input.bytes().try_into().map(u128::from_le_bytes).map_err(|_| LoadError::Malformed)
    }

    packed!(u128);
}

/// ビットの並びをそのまま書く浮動小数点の数。NaN の中身も変わらない。
macro_rules! floats {
    ($($type:ty as $bits:ty),* $(,)?) => {$(
        impl Save for $type {
            fn save(&self, out: &mut Writer) {
                self.to_bits().save(out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                <$bits>::load(input).map(<$type>::from_bits)
            }
        }
    )*};
}

floats!(f32 as u32, f64 as u64);

impl Save for bool {
    fn save(&self, out: &mut Writer) {
        u64::from(*self).save(out);
    }

    fn load(input: Input<'_>) -> Result<bool, LoadError> {
        match u64::load(input)? {
            0 => Ok(false),
            1 => Ok(true),
            2..=u64::MAX => Err(LoadError::Malformed),
        }
    }
}

/// 中身の無い値。
impl Save for () {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<(), LoadError> {
        if input.bytes().is_empty() { Ok(()) } else { Err(LoadError::Malformed) }
    }
}

impl Save for usize {
    fn save(&self, out: &mut Writer) {
        sake_num::len64(*self).save(out);
    }

    fn load(input: Input<'_>) -> Result<usize, LoadError> {
        usize::try_from(u64::load(input)?).map_err(|_| LoadError::Malformed)
    }
}

/// 0 にならない数。
macro_rules! nonzero {
    ($($type:ty as $inner:ty),* $(,)?) => {$(
        impl Save for $type {
            fn save(&self, out: &mut Writer) {
                self.get().save(out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                <$type>::new(<$inner>::load(input)?).ok_or(LoadError::Malformed)
            }
        }
    )*};
}

nonzero!(NonZeroU8 as u8, NonZeroU16 as u16, NonZeroU32 as u32, NonZeroU64 as u64);

impl Save for String {
    fn save(&self, out: &mut Writer) {
        out.raw(self.as_bytes());
    }

    fn load(input: Input<'_>) -> Result<String, LoadError> {
        core::str::from_utf8(input.bytes()).map(String::from).map_err(|_| LoadError::Malformed)
    }
}
