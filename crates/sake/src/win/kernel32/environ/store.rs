//! プロセスの環境の変数の並び。
//!
//! 環境は Windows では UTF-16 の「名前=値」の並びで、名前は大文字 (LCMAP_UPPERCASE の表) にして比べ、並びもその順である
//! (guest/envset.golden)。既定の ANSI コードページのバイトと往復する変数はそのバイトで持ち、往復しない変数
//! (SetEnvironmentVariableW が入れた字) は UTF-16 と ANSI の写しの両方を持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use sake_save::Save;

use crate::end::End;
use crate::run::CodePage;
use crate::win::kernel32::codepage::{ansi, cp932, western_unit};
use crate::win::kernel32::ctype::upper;
use crate::win::state;

/// 変数の名前か値: UTF-16 の単位と、ANSI のバイト。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::win::kernel32) struct Text {
    /// UTF-16 の単位。
    pub units: Vec<u16>,
    /// 既定の ANSI コードページのバイト (A の関数が読むもの)。
    pub bytes: Vec<u8>,
}

/// ANSI のバイトの UTF-16 の単位 (932 の変換できない列は置き換える)。
fn decode(bytes: &[u8], code_page: CodePage) -> Result<Vec<u16>, End> {
    Ok(match code_page {
        CodePage::Western => bytes.iter().map(|byte| western_unit(*byte)).collect(),
        CodePage::Japanese => cp932::decode(bytes, cp932::Invalid::Replace).map_err(|_| state("932 の置き換える変換が失敗した"))?,
    })
}

impl Text {
    /// ANSI のバイトで入れる名前か値。
    pub(in crate::win::kernel32) fn from_bytes(bytes: Vec<u8>, code_page: CodePage) -> Result<Text, End> {
        Ok(Text { units: decode(&bytes, code_page)?, bytes })
    }

    /// UTF-16 で入れる名前か値。ANSI の写しを作れなければ `None`。
    pub(in crate::win::kernel32) fn from_units(units: Vec<u16>, code_page: CodePage) -> Option<Text> {
        let bytes = ansi(&units, code_page)?;
        Some(Text { units, bytes })
    }

    /// ANSI のバイトに戻して同じ単位になるか。
    fn round_trips(&self, code_page: CodePage) -> Result<bool, End> {
        Ok(decode(&self.bytes, code_page)? == self.units)
    }

    /// 比べるための大文字の単位。
    fn folded(units: &[u16]) -> Vec<u16> {
        units.iter().map(|&unit| upper(unit)).collect()
    }
}

/// ANSI と往復しない変数。
#[derive(Debug, Clone, Save)]
pub(in crate::win) struct Variable {
    /// 名前の単位。
    #[save(1)]
    name: Vec<u16>,
    /// 値の単位。
    #[save(2)]
    value: Vec<u16>,
    /// 名前の ANSI の写し。
    #[save(3)]
    name_bytes: Vec<u8>,
    /// 値の ANSI の写し。
    #[save(4)]
    value_bytes: Vec<u8>,
}

/// プロセスの環境。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Environment {
    /// ANSI と往復する変数: ASCII の大文字にした名前から、元の名前と値へ。
    #[save(1)]
    vars: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
    /// `GetEnvironmentStringsA` が置いた写し: 先頭から長さへ。
    #[save(2)]
    pub(super) blocks: BTreeMap<u32, u32>,
    /// `GetEnvironmentStringsW` が置いた写し: 先頭から長さへ。
    #[save(3)]
    pub(super) wide_blocks: BTreeMap<u32, u32>,
    /// ANSI と往復しない変数: 大文字にした名前の単位から。
    #[save(4, absent = BTreeMap::new())]
    exotic: BTreeMap<Vec<u16>, Variable>,
}

/// 見付けた変数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::win::kernel32) struct Entry {
    /// 名前。
    pub name: Text,
    /// 値。
    pub value: Text,
}

impl Environment {
    /// 子のプロセスが受け継ぐ環境: 同じ変数の並びで、写しの区画は無い。
    pub(in crate::win) fn inherited(&self) -> Environment {
        Environment { vars: self.vars.clone(), blocks: BTreeMap::new(), wide_blocks: BTreeMap::new(), exotic: self.exotic.clone() }
    }

    /// 名前 `name` (大文字にして比べる) の変数。
    ///
    /// # 契約
    /// - 拒む: 持つバイトを UTF-16 にできなければ `End`
    /// - 後: 大文字にした名前が同じ変数。無ければ `None` @test(sake::guests envset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
    pub(in crate::win::kernel32) fn find(&self, name: &[u16], code_page: CodePage) -> Result<Option<Entry>, End> {
        let folded = Text::folded(name);
        if let Some(found) = self.exotic.get(&folded) {
            return Ok(Some(Entry { name: Text { units: found.name.clone(), bytes: found.name_bytes.clone() }, value: Text { units: found.value.clone(), bytes: found.value_bytes.clone() } }));
        }
        for (spelled, value) in self.vars.values() {
            if Text::folded(&decode(spelled, code_page)?) == folded {
                return Ok(Some(Entry { name: Text::from_bytes(spelled.clone(), code_page)?, value: Text::from_bytes(value.clone(), code_page)? }));
            }
        }
        Ok(None)
    }

    /// ASCII の名前 `name` の変数の ANSI の値 (sake 自身が PATH などを引く)。
    ///
    /// # 契約
    /// - 拒む: [`Environment::find`] の拒むもの
    /// - 後: その変数の値の ANSI のバイト。無ければ `None` @test(sake::guests temppath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
    pub(in crate::win::kernel32) fn value(&self, name: &[u8], code_page: CodePage) -> Result<Option<Vec<u8>>, End> {
        let name: Vec<u16> = name.iter().map(|&byte| u16::from(byte)).collect();
        Ok(self.find(&name, code_page)?.map(|found| found.value.bytes))
    }

    /// 名前 `name` の変数を消し、消した変数の名前を返す。
    fn remove(&mut self, name: &[u16], code_page: CodePage) -> Result<Option<Text>, End> {
        let Some(found) = self.find(name, code_page)? else {
            return Ok(None);
        };
        if self.exotic.remove(&Text::folded(name)).is_none() {
            self.vars.retain(|_, (spelled, _)| *spelled != found.name.bytes);
        }
        Ok(Some(found.name))
    }

    /// 変数を入れる (値が `None` なら消す)。既にある変数は元の名前の綴りを保つ。
    ///
    /// # 契約
    /// - 拒む: 持つバイトを UTF-16 にできなければ `End`
    /// - 後: 大文字にした名前が同じ変数は高々一つ @test(set_keeps_one_variable_per_folded_name) @test(sake::guests envset::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 古い変数を消した後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (表を変えるだけ)
    pub(in crate::win::kernel32) fn set(&mut self, name: Text, value: Option<Text>, code_page: CodePage) -> Result<(), End> {
        let spelled = self.remove(&name.units, code_page)?.absent(Absent::NotFound, name);
        let Some(value) = value else {
            return Ok(());
        };
        if spelled.round_trips(code_page)? && value.round_trips(code_page)? {
            self.vars.insert(spelled.bytes.to_ascii_uppercase(), (spelled.bytes, value.bytes));
        } else {
            let folded = Text::folded(&spelled.units);
            self.exotic.insert(folded, Variable { name: spelled.units, value: value.units, name_bytes: spelled.bytes, value_bytes: value.bytes });
        }
        Ok(())
    }

    /// 全ての変数を、大文字にした名前の順に。
    fn entries(&self, code_page: CodePage) -> Result<Vec<Entry>, End> {
        let mut entries = BTreeMap::new();
        for (name, value) in self.vars.values() {
            let entry = Entry { name: Text::from_bytes(name.clone(), code_page)?, value: Text::from_bytes(value.clone(), code_page)? };
            entries.insert(Text::folded(&entry.name.units), entry);
        }
        for (folded, found) in &self.exotic {
            let entry = Entry { name: Text { units: found.name.clone(), bytes: found.name_bytes.clone() }, value: Text { units: found.value.clone(), bytes: found.value_bytes.clone() } };
            entries.insert(folded.clone(), entry);
        }
        Ok(entries.into_values().collect())
    }

    /// 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた ANSI のバイト。
    ///
    /// # 契約
    /// - 拒む: [`Environment::find`] の拒むもの
    /// - 後: 変数ごとに `名前=値` と 0、最後にもう一つ 0 (変数が無ければ 0 が二つ) @test(sake::guests environ::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 変数の数と長さはどれでも (並べるだけ)
    pub(in crate::win) fn block(&self, code_page: CodePage) -> Result<Vec<u8>, End> {
        Ok(joined(self.entries(code_page)?.iter().map(|entry| (entry.name.bytes.as_slice(), entry.value.bytes.as_slice())), b'=', 0))
    }

    /// [`Environment::block`] の UTF-16 の並び。
    ///
    /// # 契約
    /// - 拒む: [`Environment::find`] の拒むもの
    /// - 後: 変数ごとに `名前=値` と 0、最後にもう一つ 0 @test(sake::guests envset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 変数の数と長さはどれでも (並べるだけ)
    pub(in crate::win) fn wide_block(&self, code_page: CodePage) -> Result<Vec<u16>, End> {
        Ok(joined(self.entries(code_page)?.iter().map(|entry| (entry.name.units.as_slice(), entry.value.units.as_slice())), u16::from(b'='), 0))
    }
}

/// `名前=値` と 0 の並びに、もう一つ 0 を足す (並びが空なら 0 を二つ)。
fn joined<'a, T: Copy + 'a>(pairs: impl Iterator<Item = (&'a [T], &'a [T])>, equals: T, end: T) -> Vec<T> {
    let mut block = Vec::new();
    for (name, value) in pairs {
        block.extend_from_slice(name);
        block.push(equals);
        block.extend_from_slice(value);
        block.push(end);
    }
    if block.is_empty() {
        block.push(end);
    }
    block.push(end);
    block
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Environment, Text};
    use crate::run::CodePage;

    proptest! {
        /// どの順に入れて消しても、大文字にした名前が同じ変数は一つで、引けば最後に入れた値になる。
        #[test]
        fn set_keeps_one_variable_per_folded_name(steps in prop::collection::vec(("[a-cA-C\u{e9}\u{c9}\u{3042}]{1,2}", prop::option::of("[x\u{3042}]{0,2}")), 0..12)) {
            let mut environment = Environment::default();
            let mut model = sake_ordered::BTreeMap::new();
            for (name, value) in steps {
                let units: Vec<u16> = name.encode_utf16().collect();
                let text = Text::from_units(units.clone(), CodePage::Western).unwrap();
                let held = value.map(|value| Text::from_units(value.encode_utf16().collect(), CodePage::Western).unwrap());
                environment.set(text, held.clone(), CodePage::Western).unwrap();
                match held {
                    Some(held) => model.insert(Text::folded(&units), held.units),
                    None => model.remove(&Text::folded(&units)),
                };
            }
            let found: Vec<(Vec<u16>, Vec<u16>)> = environment.entries(CodePage::Western).unwrap().into_iter().map(|entry| (Text::folded(&entry.name.units), entry.value.units)).collect();
            prop_assert_eq!(found, model.into_iter().collect::<Vec<_>>());
        }
    }
}
