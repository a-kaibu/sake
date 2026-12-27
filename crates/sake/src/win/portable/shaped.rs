//! 指す先の形が番地の幅で違う引数の型。番地と、呼んだプログラムの幅を持つ。

use sake_win64::types::{Kind, narrow_word};

use super::{Class, Lost, Portable};
use super::super::args::FromArg;
use super::super::word::Word;
use crate::guest::Va;

/// 指す先の形が番地の幅で違う引数の型を作る。番地と幅を持ち、32 ビットの呼び出しは `narrow` で作る。
macro_rules! width_shaped {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            at: Va,
            width: Word,
        }

        impl $name {
            /// 32 ビットの形のもの。
            #[must_use]
            pub const fn narrow(at: Va) -> Self {
                Self { at, width: Word::Narrow }
            }

            /// 指す先の番地。
            #[must_use]
            pub const fn at(self) -> Va {
                self.at
            }

            /// プログラムの番地の幅。
            #[must_use]
            pub const fn width(self) -> Word {
                self.width
            }
        }

        impl FromArg for $name {
            fn from_arg(word: u32) -> Self {
                Self::narrow(Va::new(word))
            }
        }

        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
                Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
            }
        }
    )+};
}

width_shaped! {
    /// SECURITY_ATTRIBUTES を指す引数。構造体の形は番地の幅で違う (記述子の欄が 4 バイトか 8 バイト) ので、欄の場所はこの型が持つ。
    SecurityIn,
    /// HANDLE の並びを指す引数。要素の大きさは番地の幅で違う。
    HandlesIn,
    /// SYSTEM_INFO の書き戻し先。番地とマスクの欄は幅で違う。
    SystemInfoOut,
    /// STARTUPINFO の書き戻し先。番地とハンドルの欄は幅で違う。
    StartupInfoOut,
    /// VARIANT の番地。全体の長さは幅で違うが、種類と値の欄の位置は同じ。
    VariantAt,
    /// IO_STATUS_BLOCK の番地。欄の幅が違う。
    IoStatusAt,
    /// SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX の書き戻し先。中の番地の幅の欄がある。
    ProcessorInfoAt,
    /// CRITICAL_SECTION の番地。
    SectionAt,
    /// OVERLAPPED の番地。欄の位置は幅で違う。
    OverlappedAt,
    /// プログラムの関数の番地。呼ぶ形は幅で違う。
    CodeAt,
    /// FLASHWINFO を指す引数。HWND の欄の大きさと場所が番地の幅で違う。
    FlashInfoIn,
}

impl SecurityIn {
    /// NULL か。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.at.get() == 0
    }
}

impl HandlesIn {
    /// 一つの要素のバイト数。
    #[must_use]
    pub const fn stride(self) -> usize {
        match self.width {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    /// 読んだバイト `bytes` のハンドルの並び。32 ビットのハンドルの符号を広げた形でない要素があれば `None`。
    #[must_use]
    pub fn handles(self, bytes: &[u8]) -> Option<Vec<u32>> {
        match self.width {
            Word::Narrow => Some(bytes.as_chunks().0.iter().copied().map(u32::from_le_bytes).collect()),
            Word::Wide => bytes.as_chunks().0.iter().map(|element| narrow_word(Kind::Handle, u64::from_le_bytes(*element)).ok()).collect(),
        }
    }
}
