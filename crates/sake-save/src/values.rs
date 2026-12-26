//! 標準の型の保存。
//!
//! `usize` は、並びの中の位置と数に使うものとして、64 ビットの数で書く。読むホストの幅に入らなければ拒む。

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::num::{NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64};

use crate::shape::{Field, Number, Shape, Shapes};
use crate::{Input, LoadError, Save, Writer, fields, number, variant};

/// 数の並び。その幅のリトルエンディアンで詰めて書く。
macro_rules! packed {
    ($type:ty, $number:expr) => {
        fn shape(_: &Shapes) -> Shape {
            Shape::Number($number)
        }

        fn shape_all(_: &Shapes) -> Shape {
            Shape::Packed($number)
        }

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

    packed!(u64, Number::Unsigned(64));
}

/// 他の幅の数。一つなら `$wide` と同じ形で書くので、欄の幅は後で広げられる。
macro_rules! numbers {
    ($($type:ty as $wide:ty: $sign:ident),* $(,)?) => {$(
        impl Save for $type {
            fn save(&self, out: &mut Writer) {
                <$wide>::from(*self).save(out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                <$type>::try_from(<$wide>::load(input)?).map_err(|_| LoadError::Malformed)
            }

            packed!($type, Number::$sign(<$type>::BITS));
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

    fn shape(_: &Shapes) -> Shape {
        Shape::Number(Number::Unsigned(u8::BITS))
    }

    fn shape_all(_: &Shapes) -> Shape {
        Shape::Packed(Number::Unsigned(u8::BITS))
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

numbers!(u16 as u64: Unsigned, u32 as u64: Unsigned, i8 as i64: Signed, i16 as i64: Signed, i32 as i64: Signed);

/// 符号のある数は、0 に近いほど短くなるように符号を最下位に置く。
impl Save for i64 {
    fn save(&self, out: &mut Writer) {
        ((self << 1) ^ (self >> 63)).cast_unsigned().save(out);
    }

    fn load(input: Input<'_>) -> Result<i64, LoadError> {
        let folded = u64::load(input)?;
        Ok((folded >> 1).cast_signed() ^ (folded & 1).cast_signed().wrapping_neg())
    }

    packed!(i64, Number::Signed(64));
}

/// 可変長の数は 64 ビットまでなので、いつも 16 バイトで書く (XMM のレジスタなど、ビットの並びとして使う値)。
impl Save for u128 {
    fn save(&self, out: &mut Writer) {
        out.raw(&self.to_le_bytes());
    }

    fn load(input: Input<'_>) -> Result<u128, LoadError> {
        input.bytes().try_into().map(u128::from_le_bytes).map_err(|_| LoadError::Malformed)
    }

    packed!(u128, Number::Unsigned(128));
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

            fn shape(_: &Shapes) -> Shape {
                Shape::Number(Number::Float(<$bits>::BITS))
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

    fn shape(_: &Shapes) -> Shape {
        Shape::Number(Number::Bool)
    }
}

/// 中身の無い値。
impl Save for () {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<(), LoadError> {
        if input.bytes().is_empty() { Ok(()) } else { Err(LoadError::Malformed) }
    }

    fn shape(_: &Shapes) -> Shape {
        Shape::tuple([])
    }
}

impl Save for usize {
    fn save(&self, out: &mut Writer) {
        sake_num::len64(*self).save(out);
    }

    fn load(input: Input<'_>) -> Result<usize, LoadError> {
        usize::try_from(u64::load(input)?).map_err(|_| LoadError::Malformed)
    }

    fn shape(_: &Shapes) -> Shape {
        Shape::Number(Number::Size)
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

            fn shape(_: &Shapes) -> Shape {
                Shape::NonZero(Number::Unsigned(<$inner>::BITS))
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

    fn shape(_: &Shapes) -> Shape {
        Shape::Text
    }
}

impl<T: Save> Save for Option<T> {
    fn save(&self, out: &mut Writer) {
        if let Some(value) = self {
            out.field(1, value);
        }
    }

    fn load(input: Input<'_>) -> Result<Option<T>, LoadError> {
        let [value] = fields(input, [1], &[])?;
        value.map(T::load).transpose()
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::fields([(1, Field::Optional(T::shape(shapes)))], &[])
    }
}

/// `Ok` を 1 番、`Err` を 2 番の種類にする。
impl<T: Save, E: Save> Save for Result<T, E> {
    fn save(&self, out: &mut Writer) {
        match self {
            Ok(value) => out.variant(1, |out| out.field(1, value)),
            Err(error) => out.variant(2, |out| out.field(1, error)),
        }
    }

    fn load(input: Input<'_>) -> Result<Result<T, E>, LoadError> {
        let (tag, body) = variant(input)?;
        let [value] = fields(body, [1], &[])?;
        let value = value.ok_or(LoadError::Malformed)?;
        match tag {
            1 => T::load(value).map(Ok),
            2 => E::load(value).map(Err),
            0 | 3..=u64::MAX => Err(LoadError::Newer),
        }
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::kinds([(1, Shape::tuple([T::shape(shapes)])), (2, Shape::tuple([E::shape(shapes)]))])
    }
}

/// 中身をそのまま書く入れ物。`Rc` は中身を書くので、同じ中身を分け合っていたことは残らない。
macro_rules! holders {
    ($($holder:ident),*) => {$(
        impl<T: Save> Save for $holder<T> {
            fn save(&self, out: &mut Writer) {
                T::save(self, out);
            }

            fn load(input: Input<'_>) -> Result<$holder<T>, LoadError> {
                T::load(input).map($holder::new)
            }

            fn shape(shapes: &Shapes) -> Shape {
                T::shape(shapes)
            }
        }
    )*};
}

holders!(Box, Rc);

impl<T: Save, const N: usize> Save for [T; N] {
    fn save(&self, out: &mut Writer) {
        T::save_slice(self, out);
    }

    fn load(input: Input<'_>) -> Result<[T; N], LoadError> {
        T::load_all(input)?.try_into().map_err(|_| LoadError::Malformed)
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::Array(N, Box::new(T::shape_all(shapes)))
    }
}

/// 順のある入れ物。`Rc` は中身を書くので、同じ中身を分け合っていたことは残らない。`$write` は並びを書く手順。
macro_rules! lists {
    ($write:expr => $($type:ty),* $(,)?) => {$(
        impl<T: Save> Save for $type {
            fn save(&self, out: &mut Writer) {
                let write: fn(&Self, &mut Writer) = $write;
                write(self, out);
            }

            fn load(input: Input<'_>) -> Result<$type, LoadError> {
                T::load_all(input).map(<$type>::from)
            }

            fn shape(shapes: &Shapes) -> Shape {
                T::shape_all(shapes)
            }
        }
    )*};
}

lists!(|items, out| T::save_slice(items, out) => Vec<T>, Box<[T]>, Rc<[T]>);
lists!(|items, out| T::save_all(items.iter(), out) => VecDeque<T>);

/// 前から厳密に大きくなる並びか。
fn ascending<'a, T: Ord + 'a>(mut items: impl Iterator<Item = &'a T>) -> bool {
    let Some(mut last) = items.next() else { return true };
    for item in items {
        if *item <= *last {
            return false;
        }
        last = item;
    }
    true
}

/// `sake_ordered` の対応表と集合を、鍵の順に並べたバイト列にする (標準の型と同じ形)。
macro_rules! tables {
    ($($set:ident)::+, $($map:ident)::+) => {
        impl<T: Save + Ord> Save for $($set)::+<T> {
            fn save(&self, out: &mut Writer) {
                T::save_all(self.iter(), out);
            }

            fn load(input: Input<'_>) -> Result<Self, LoadError> {
                let items = T::load_all(input)?;
                if ascending(items.iter()) { Ok(items.into_iter().collect()) } else { Err(LoadError::Malformed) }
            }

            fn shape(shapes: &Shapes) -> Shape {
                T::shape_all(shapes)
            }
        }

        impl<K: Save + Ord, V: Save> Save for $($map)::+<K, V> {
            fn save(&self, out: &mut Writer) {
                for (key, value) in self {
                    out.chunk(|out| {
                        out.field(1, key);
                        out.field(2, value);
                    });
                }
            }

            fn load(input: Input<'_>) -> Result<Self, LoadError> {
                let entries = <(K, V)>::load_all(input)?;
                if ascending(entries.iter().map(|(key, _)| key)) { Ok(entries.into_iter().collect()) } else { Err(LoadError::Malformed) }
            }

            fn shape(shapes: &Shapes) -> Shape {
                <(K, V)>::shape_all(shapes)
            }
        }
    };
}

tables!(sake_ordered::BTreeSet, sake_ordered::BTreeMap);

/// 範囲は、初めと終わりの二つ組で書く。
impl<T: Save> Save for core::ops::Range<T> {
    fn save(&self, out: &mut Writer) {
        out.field(1, &self.start);
        out.field(2, &self.end);
    }

    fn load(input: Input<'_>) -> Result<core::ops::Range<T>, LoadError> {
        let (start, end) = <(T, T)>::load(input)?;
        Ok(start..end)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(T, T)>::shape(shapes)
    }
}

/// 組。前から 1 番、2 番の欄にする。
macro_rules! tuples {
    ($(($($type:ident $bind:ident $number:literal),+);)*) => {$(
        impl<$($type: Save),+> Save for ($($type,)+) {
            fn save(&self, out: &mut Writer) {
                let ($($bind,)+) = self;
                $(out.field($number, $bind);)+
            }

            fn load(input: Input<'_>) -> Result<Self, LoadError> {
                let [$($bind),+] = fields(input, [$($number),+], &[])?;
                Ok(($($type::load($bind.ok_or(LoadError::Malformed)?)?,)+))
            }

            fn shape(shapes: &Shapes) -> Shape {
                Shape::tuple([$($type::shape(shapes)),+])
            }
        }
    )*};
}

tuples! {
    (A a 1, B b 2);
    (A a 1, B b 2, C c 3);
    (A a 1, B b 2, C c 3, D d 4);
}
