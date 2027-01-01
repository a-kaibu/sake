//! ウィンドウのメッセージの二つの引数 (WPARAM・LPARAM)。番地と同じ幅の値で、64 ビットのプログラムの値をそのまま持つ。

#[cfg(test)]
mod tests;

use super::{Class, Lost, Portable};
use sake_save::Save;
use crate::args::FromArg;
use crate::word::Word;

/// WPARAM。32 ビットのプログラムの値は、上の語を 0 にして持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageWparam(pub u64);

/// LPARAM。32 ビットのプログラムの値は、符号を広げて持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageLparam(pub u64);

impl FromArg for MessageWparam {
    fn from_arg(word: u32) -> Self {
        Self(u64::from(word))
    }
}

impl FromArg for MessageLparam {
    fn from_arg(word: u32) -> Self {
        Self(i64::from(word.cast_signed()).cast_unsigned())
    }
}

/// LPARAM を、呼んだプログラムの番地の幅と一緒に持つもの。指す先の構造体の形が幅で変わるメッセージを受ける関数の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ProcedureLparam {
    /// 値。32 ビットのプログラムの値は、符号を広げて持つ。
    pub value: u64,
    /// 呼んだプログラムの番地の幅。
    pub width: Word,
}

impl FromArg for ProcedureLparam {
    fn from_arg(word: u32) -> Self {
        Self { value: MessageLparam::from_arg(word).0, width: Word::Narrow }
    }
}

impl Portable for ProcedureLparam {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
        MessageLparam::from_slot(slot, width).map(|MessageLparam(value)| Self { value, width })
    }
}

macro_rules! message_word {
    ($($name:ident),+) => {$(
        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
                Ok(match width {
                    Word::Wide => Self(slot),
                    // 32 ビットの呼び出しのスロットは、下の語だけが値。
                    Word::Narrow => Self::from_arg(Class::Low.word(slot)?),
                })
            }
        }
    )+};
}

message_word!(MessageWparam, MessageLparam);
