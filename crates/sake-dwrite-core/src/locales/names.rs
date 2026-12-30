//! 地域の名前を NLS に尋ねる規則。
//!
//! 二つの規則がある。形式と、文脈か伝統の数字の置き換えは、区切りの並びだけを見る ([`super::tagged`])。数字の置き換えは Windows の NLS にも
//! 名前を尋ねる ([`Names::find`])。NLS は形の合う名前を受け、受けた名前を `-` と `_` を区別せずに覚えるので、前に受けた名前なら、
//! 形の合わない `_` の区切りでも受ける。Windows 実機の約二万の名前で確かめた (guest/dwlocale.golden)。

use super::{HYPHEN, LONGEST, folded, shaped};
use crate::tags::lower;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeSet;

/// 伝統の数字を DirectWrite 自身が知る言語。文脈か伝統の置き換えは、これらの言語の名前を NLS に尋ねない。
const NATIVE: [&str; 29] = [
    "ar", "as", "bn", "bo", "en", "fa", "gu", "hi", "hi-latn", "km", "kn", "kok", "lo", "ml", "mn-mong", "mr", "ne", "or", "pa", "pa-arab", "pa-guru", "ps", "sa", "syr", "ta", "te", "th", "ug", "ur",
];

/// NLS の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// 名前そのもの。
    Exact,
    /// 後ろの部分を除いた名前 (最後のエラーは ERROR_INVALID_PARAMETER になる)。
    Shortened,
    /// 無い (最後のエラーは ERROR_INVALID_PARAMETER になる)。
    Unknown,
}

/// DirectWrite 自身が伝統の数字を知る言語の名前か。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに、[`NATIVE`] のどれかと同じか、その後に `-` が続くなら真 @test(native_digits_follow_the_language) @test(sake::guests dwlocale::the_default_host_matches_windows)
#[must_use]
pub fn native(name: &[u16]) -> bool {
    for language in NATIVE {
        let mut rest = name;
        let mut same = true;
        for byte in language.bytes() {
            match rest.split_first() {
                Some((&unit, after)) if lower(unit) == u16::from(byte) => rest = after,
                Some(_) | None => {
                    same = false;
                    break;
                }
            }
        }
        if same && (rest.is_empty() || rest.first() == Some(&HYPHEN)) {
            return true;
        }
    }
    false
}

/// NLS が受けて覚えた名前 ([`folded`] の並び)。
#[derive(Debug, Default, Save)]
pub struct Names {
    seen: BTreeSet<Vec<u16>>,
}

impl Names {
    /// `name` を NLS に尋ねる。`installed` は Windows の地域の表にある名前か (小文字、`-` の区切り)。
    ///
    /// # 契約
    /// - 後: 表にあるか、前に受けたか、形の合う名前 ([`shaped`]) なら `Exact`。そうでなければ、最も後ろの `-` の前までから順に短くし、受ける名前があれば `Shortened`、無ければ `Unknown`。受けた名前は覚える @test(an_accepted_name_is_remembered_with_either_joint) @test(sake::guests dwlocale::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u16], _) -> Found)]
    pub fn find(&mut self, name: &[u16], installed: impl Fn(&[u16]) -> bool) -> Found {
        if self.accepts(name, &installed) {
            return Found::Exact;
        }
        for (at, unit) in name.iter().enumerate().rev() {
            if *unit != HYPHEN || at == 0 {
                continue;
            }
            if self.accepts(name.get(..at).absent_default(Absent::PastEnd), &installed) {
                return Found::Shortened;
            }
        }
        Found::Unknown
    }

    /// 一つの名前を受けるか。
    ///
    /// # 契約
    /// - 後: 表にあるか、前に受けたか、形の合う名前なら真で、その名前を覚える @test(an_accepted_name_is_remembered_with_either_joint)
    #[flux_rs::spec(fn(&mut Self, &[u16], _) -> bool)]
    fn accepts(&mut self, name: &[u16], installed: impl Fn(&[u16]) -> bool) -> bool {
        if name.len() > LONGEST {
            return false;
        }
        let key: Vec<u16> = name.iter().map(|&unit| folded(unit)).collect();
        if self.seen.contains(&key) {
            return true;
        }
        if !shaped(name) && !installed(&key) {
            return false;
        }
        self.seen.insert(key);
        true
    }
}

#[cfg(test)]
mod tests;
