//! ゲストが呼ぶ SetDefaults と Set* の、引数の読み方。

use sake_winapi::args::{ComObject, DataLength, Passed};
use sake_winapi::guest::Va;

use super::{Data, Values, Writing};
use crate::constants::write::{Kind, Layout, Source, whole_words};

/// SetDefaults。
pub struct SetDefaults;

impl Values for SetDefaults {
    type Args = (ComObject, ComObject);

    fn wanted((this, device): Self::Args) -> (ComObject, ComObject, Writing) {
        (this, device, Writing::Defaults)
    }
}

/// SetValue: 定数の型のままのバイトの値。
pub struct SetValue;

impl Values for SetValue {
    type Args = (ComObject, ComObject, Va, Va, DataLength);

    fn wanted((this, device, handle, data, bytes): Self::Args) -> (ComObject, ComObject, Writing) {
        let source = Source { kind: None, layout: Layout::Dense, gathered: false };
        (this, device, Writing::Value { handle, source, data: Data::At(data), words: whole_words(bytes.0) })
    }
}

macro_rules! singles {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Passed);

            fn wanted((this, device, handle, value): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::$kind), layout: Layout::Dense, gathered: false };
                (this, device, Writing::Value { handle, source, data: Data::Word(value.0), words: 1 })
            }
        }
    )+};
}

singles! {
    /// SetBool。
    SetBool => Bool,
    /// SetInt。
    SetInt => Int,
    /// SetFloat。
    SetFloat => Float,
}

macro_rules! arrays {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident $layout:ident $gathered:literal,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Va, DataLength);

            fn wanted((this, device, handle, data, count): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::$kind), layout: Layout::$layout, gathered: $gathered };
                let data = if source.gathered { Data::Pointers(data) } else { Data::At(data) };
                (this, device, Writing::Value { handle, source, data, words: source.words(count.0) })
            }
        }
    )+};
}

arrays! {
    /// SetBoolArray。
    SetBoolArray => Bool Dense false,
    /// SetIntArray。
    SetIntArray => Int Dense false,
    /// SetFloatArray。
    SetFloatArray => Float Dense false,
    /// SetVectorArray。
    SetVectorArray => Float Lanes false,
    /// SetMatrixArray。
    SetMatrixArray => Float Blocks false,
    /// SetMatrixPointerArray。
    SetMatrixPointerArray => Float Blocks true,
    /// SetMatrixTransposeArray。
    SetMatrixTransposeArray => Float Transposed false,
    /// SetMatrixTransposePointerArray。
    SetMatrixTransposePointerArray => Float Transposed true,
}

macro_rules! ones {
    ($($(#[doc = $doc:literal])+ $name:ident => $layout:ident,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Va);

            fn wanted((this, device, handle, data): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::Float), layout: Layout::$layout, gathered: false };
                (this, device, Writing::Value { handle, source, data: Data::At(data), words: source.words(1) })
            }
        }
    )+};
}

ones! {
    /// SetVector。
    SetVector => Lanes,
    /// SetMatrix。
    SetMatrix => Blocks,
    /// SetMatrixTranspose。
    SetMatrixTranspose => Transposed,
}
