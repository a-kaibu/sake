//! 他の値を中に持つ、標準の型の保存。

use smallvec::SmallVec;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::vec::Vec;
use crate::{Input, LoadError, Save, Writer, fields, variant};

impl<T: Save> Save for Option<T> {
    fn save(&self, out: &mut Writer) {
        if let Some(value) = self {
            out.field(value);
        }
    }

    fn load(input: Input<'_>) -> Result<Option<T>, LoadError> {
        if input.bytes().is_empty() {
            return Ok(None);
        }
        let [value] = fields(input)?;
        T::load(value).map(Some)
    }
}

/// `Ok` と `Err` の順の種類にする。
impl<T: Save, E: Save> Save for Result<T, E> {
    fn save(&self, out: &mut Writer) {
        match self {
            Ok(value) => {
                out.tag(0);
                value.save(out);
            }
            Err(error) => {
                out.tag(1);
                error.save(out);
            }
        }
    }

    fn load(input: Input<'_>) -> Result<Result<T, E>, LoadError> {
        let (tag, value) = variant(input)?;
        match tag {
            0 => T::load(value).map(Ok),
            1 => E::load(value).map(Err),
            2..=u64::MAX => Err(LoadError::Malformed),
        }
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
        }
    )*};
}

lists!(|items, out| T::save_slice(items, out) => Vec<T>, Box<[T]>, Rc<[T]>);
lists!(|items, out| T::save_all(items.iter(), out) => VecDeque<T>);

/// 短ければ置き場を確保しない並び。書く形は `Vec` と同じ。
impl<T: Save, A: smallvec::Array<Item = T>> Save for SmallVec<A> {
    fn save(&self, out: &mut Writer) {
        T::save_slice(self, out);
    }

    fn load(input: Input<'_>) -> Result<SmallVec<A>, LoadError> {
        T::load_all(input).map(SmallVec::from_vec)
    }
}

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
        }

        impl<K: Save + Ord, V: Save> Save for $($map)::+<K, V> {
            fn save(&self, out: &mut Writer) {
                for (key, value) in self {
                    out.chunk(|out| {
                        out.field(key);
                        out.field(value);
                    });
                }
            }

            fn load(input: Input<'_>) -> Result<Self, LoadError> {
                let entries = <(K, V)>::load_all(input)?;
                if ascending(entries.iter().map(|(key, _)| key)) { Ok(entries.into_iter().collect()) } else { Err(LoadError::Malformed) }
            }
        }
    };
}

tables!(sake_ordered::BTreeSet, sake_ordered::BTreeMap);

/// 範囲は、初めと終わりの二つ組で書く。
impl<T: Save> Save for core::ops::Range<T> {
    fn save(&self, out: &mut Writer) {
        out.field(&self.start);
        out.field(&self.end);
    }

    fn load(input: Input<'_>) -> Result<core::ops::Range<T>, LoadError> {
        let (start, end) = <(T, T)>::load(input)?;
        Ok(start..end)
    }
}

/// 組。前からの順の欄にする。
macro_rules! tuples {
    ($(($($type:ident $bind:ident),+);)*) => {$(
        impl<$($type: Save),+> Save for ($($type,)+) {
            fn save(&self, out: &mut Writer) {
                let ($($bind,)+) = self;
                $(out.field($bind);)+
            }

            fn load(input: Input<'_>) -> Result<Self, LoadError> {
                let [$($bind),+] = fields(input)?;
                Ok(($($type::load($bind)?,)+))
            }
        }
    )*};
}

tuples! {
    (A a, B b);
    (A a, B b, C c);
    (A a, B b, C c, D d);
}
