//! 数字の置き換えの設定を SCRIPT_CONTROL と SCRIPT_STATE へ移す計算。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use crate::itemize::{CONTEXTUAL, SUBSTITUTE};

/// SCRIPT_DIGITSUBSTITUTE の置き換え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Substitution {
    /// SCRIPT_DIGITSUBSTITUTE_CONTEXT: 前の文字の書き方に従う。
    Context,
    /// SCRIPT_DIGITSUBSTITUTE_NONE: 置き換えない。
    Never,
    /// SCRIPT_DIGITSUBSTITUTE_NATIONAL: 国の数字にする。
    National,
    /// SCRIPT_DIGITSUBSTITUTE_TRADITIONAL: 伝統の数字にする。
    Traditional,
}

impl Substitution {
    /// 下のバイトが `code` の置き換え方。
    ///
    /// # 契約
    /// - 拒む: 3 より大きい値は `None`
    /// - 後: 値の順の置き換え方 @kani(usp10_applied_digits)
    ///
    /// 篩型で絞らない: 値はどの値でも (外なら断る)
    #[flux_rs::spec(fn(u32) -> Option<Substitution>)]
    const fn of(code: u32) -> Option<Substitution> {
        match code & 0xFF {
            0 => Some(Substitution::Context),
            1 => Some(Substitution::Never),
            2 => Some(Substitution::National),
            3 => Some(Substitution::Traditional),
            _ => None,
        }
    }
}

/// 数字の置き換えの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// 数字の言語の語。
    pub languages: u32,
    /// 置き換え方。
    pub code: u32,
}

/// 設定を移す先の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// SCRIPT_CONTROL の語。
    pub control: u32,
    /// SCRIPT_STATE の語。
    pub state: u16,
}

/// 設定 `setting` を、`words` に移した二語。
///
/// # 契約
/// - 拒む: 知らない置き換え方なら `None`
/// - 後: SCRIPT_CONTROL の下の 16 ビットは数字の言語 (前の文字に従うか伝統の数字なら伝統の数字の言語、他は国の数字の言語)、fContextDigits は前の文字に従うときだけ立つ。SCRIPT_STATE の fDigitSubstitute は置き換えるときだけ立つ。他のビットは変えない @kani(usp10_applied_digits) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ビットを移すだけ)
#[must_use]
#[flux_rs::spec(fn(Setting, Words) -> Option<Words>)]
pub const fn applied(setting: Setting, words: Words) -> Option<Words> {
    let (Setting { languages, code }, Words { control, state }) = (setting, words);
    let kept = control & !(CONTEXTUAL | 0xFFFF);
    let (national, traditional) = (languages & 0xFFFF, languages >> 16);
    match Substitution::of(code) {
        Some(Substitution::Context) => Some(Words { control: kept | CONTEXTUAL | traditional, state: state | SUBSTITUTE }),
        Some(Substitution::Never) => Some(Words { control: kept | national, state: state & !SUBSTITUTE }),
        Some(Substitution::National) => Some(Words { control: kept | national, state: state | SUBSTITUTE }),
        Some(Substitution::Traditional) => Some(Words { control: kept | traditional, state: state | SUBSTITUTE }),
        None => None,
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
