//! 書き戻し先の引数。

use sake_mem::guest::Va;
use sake_save::Save;
use sake_win64::types::{Kind, widen_word};

use super::{Class, Lost, Portable};
use crate::args::FromArg;
use crate::word::Word;

#[cfg(test)]
mod tests;

/// 書き戻し先に書くバイト (プログラムの番地の幅)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoded {
    /// 32 ビットのプログラムの 4 バイト。
    Narrow([u8; 4]),
    /// x64 のプログラムの 8 バイト。
    Wide([u8; 8]),
}

impl core::ops::Deref for Encoded {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Narrow(bytes) => bytes,
            Self::Wide(bytes) => bytes,
        }
    }
}

/// ハンドル・番地・大きさを書き戻す引数の型を作る。書くバイトは [`Encoded`] でしか作れないので、処理の関数は幅を取り違えない。
/// `$kind` は x64 へ広げるときの型情報の表の種類 (ハンドルは符号を、番地と大きさは 0 を広げる)。
macro_rules! out_types {
    ($($(#[$doc:meta])* $name:ident: $kind:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
        pub struct $name {
            at: Va,
            width: Word,
        }

        impl $name {
            /// 4 バイトの書き戻し先。
            #[must_use]
            pub const fn narrow(at: Va) -> Self {
                Self { at, width: Word::Narrow }
            }

            /// 番地の幅が `width` のプログラムの構造体の、番地 `at` の欄。
            #[must_use]
            pub const fn field(width: Word, at: Va) -> Self {
                Self { at, width }
            }

            /// ここから幅ごとに並ぶ配列の `index` 番目の書き戻し先。
            #[must_use]
            pub const fn element(self, index: u32) -> Self {
                Self { at: Va::new(self.at.get().wrapping_add(index.wrapping_mul(self.width.size()))), width: self.width }
            }

            /// 書き戻し先の番地。
            #[must_use]
            pub const fn at(self) -> Va {
                self.at
            }

            /// プログラムの番地の幅。
            #[must_use]
            pub const fn width(self) -> Word {
                self.width
            }

            /// 32 ビットの形の書き戻し先か。
            #[must_use]
            pub const fn is_narrow(self) -> bool {
                matches!(self.width, Word::Narrow)
            }

            /// 32 ビットの値 `value` を書くときのバイト。
            #[must_use]
            pub fn encoded(self, value: u32) -> Encoded {
                match self.width {
                    Word::Narrow => Encoded::Narrow(value.to_le_bytes()),
                    Word::Wide => Encoded::Wide(widen_word(Kind::$kind, value).to_le_bytes()),
                }
            }
        }

        impl $name {
            /// 番地の幅の値 `value` を書くときのバイト。32 ビットのプログラムへは下の 32 ビットに収まる値だけを書ける。
            ///
            /// # 契約
            /// - 拒む: 32 ビットのプログラムへ収まらない値なら [`Lost`] @test(a_long_word_keeps_its_width)
            pub fn encoded_long(self, value: u64) -> Result<Encoded, Lost> {
                Ok(match self.width {
                    Word::Narrow => Encoded::Narrow(Class::Address.word(value)?.to_le_bytes()),
                    Word::Wide => Encoded::Wide(value.to_le_bytes()),
                })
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

out_types! {
    /// ハンドルの書き戻し先。
    HandleOut: Handle,
    /// 番地か大きさ (ポインタの幅の符号の無い値) の書き戻し先。
    WordOut: Unsigned,
}

/// ポインタの幅の欄が並ぶ配列の番地 (文字列の番地の配列、番地の幅の欄を持つ構造体の配列)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct PointerList {
    /// 初めの欄の番地。
    pub at: Va,
    /// 一つの欄の幅。
    pub width: Word,
}

impl PointerList {
    /// `index` 番目の欄の番地。どの欄も下の 4 バイトが値 (sake の渡す番地と値は 4 GiB より下)。
    ///
    /// # 契約
    /// - 後: 幅の `index` 倍だけ先 @test(a_list_steps_by_its_width)
    #[must_use]
    pub const fn slot(self, index: u32) -> Va {
        Va::new(self.at.get().wrapping_add(index.wrapping_mul(self.width.size())))
    }
}

impl FromArg for PointerList {
    fn from_arg(word: u32) -> Self {
        Self { at: Va::new(word), width: Word::Narrow }
    }
}

impl Portable for PointerList {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
    }
}
