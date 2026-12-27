//! プロセスの環境の変数の並び。
//!
//! 環境は Windows では UTF-16 の「名前=値」の並びで、名前は大文字 (LCMAP_UPPERCASE の表) にして比べ、並びもその順である
//! (guest/envset.golden)。既定の ANSI コードページのバイトと往復する変数はそのバイトで持ち、往復しない変数
//! (SetEnvironmentVariableW が入れた字) は UTF-16 と ANSI の写しの両方を持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use sake_save::Save;

use crate::codepage::western::western_unit;
use crate::codepage::{CodePage, ansi, cp932};
use crate::ctype::upper;

#[cfg(test)]
mod tests;

/// 変数の名前か値: UTF-16 の単位と、ANSI のバイト。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// UTF-16 の単位。
    pub units: Vec<u16>,
    /// 既定の ANSI コードページのバイト (A の関数が読むもの)。
    pub bytes: Vec<u8>,
}

/// ANSI のバイトの UTF-16 の単位 (932 の変換できない列は置き換える)。
fn decode(bytes: &[u8], code_page: CodePage) -> Result<Vec<u16>, &'static str> {
    Ok(match code_page {
        CodePage::Western => bytes.iter().map(|byte| western_unit(*byte)).collect(),
        CodePage::Japanese => cp932::decode(bytes, cp932::Invalid::Replace).map_err(|_| "932 の置き換える変換が失敗した")?,
    })
}

impl Text {
    /// ANSI のバイトで入れる名前か値。
    pub fn from_bytes(bytes: Vec<u8>, code_page: CodePage) -> Result<Text, &'static str> {
        Ok(Text { units: decode(&bytes, code_page)?, bytes })
    }

    /// UTF-16 で入れる名前か値。ANSI の写しを作れなければ `None`。
    #[must_use]
    pub fn from_units(units: Vec<u16>, code_page: CodePage) -> Option<Text> {
        let bytes = ansi(&units, code_page)?;
        Some(Text { units, bytes })
    }

    /// ANSI のバイトに戻して同じ単位になるか。
    fn round_trips(&self, code_page: CodePage) -> Result<bool, &'static str> {
        Ok(decode(&self.bytes, code_page)? == self.units)
    }

    /// 比べるための大文字の単位。
    fn folded(units: &[u16]) -> Vec<u16> {
        units.iter().map(|&unit| upper(unit)).collect()
    }
}

/// ANSI と往復しない変数。
#[derive(Debug, Clone, Save)]
struct Variable {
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

/// 写しの形: A の関数の ANSI のバイトか、W の関数の UTF-16 の単位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// ANSI のバイト。
    Narrow,
    /// UTF-16 の単位。
    Wide,
}

/// ゲストの区画に置いた写し。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// 区画の先頭。
    pub base: u32,
    /// 区画の長さ。
    pub len: u32,
}

/// プロセスの環境。
#[derive(Debug, Default, Save)]
pub struct Environment {
    /// ANSI と往復する変数: ASCII の大文字にした名前から、元の名前と値へ。
    #[save(1)]
    vars: BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>,
    /// `GetEnvironmentStringsA` が置いた写し: 先頭から長さへ。
    #[save(2)]
    blocks: BTreeMap<u32, u32>,
    /// `GetEnvironmentStringsW` が置いた写し: 先頭から長さへ。
    #[save(3)]
    wide_blocks: BTreeMap<u32, u32>,
    /// ANSI と往復しない変数: 大文字にした名前の単位から。
    #[save(4)]
    exotic: BTreeMap<Vec<u16>, Variable>,
}

/// 見付けた変数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// 名前。
    pub name: Text,
    /// 値。
    pub value: Text,
}

impl Environment {
    /// 返していない写しに足す。
    ///
    /// # 契約
    /// - 後: `form` の写しとして `placed.base` を覚える @test(placed_blocks_are_freed_once)
    pub fn placed(&mut self, form: Form, placed: Placed) {
        self.of_mut(form).insert(placed.base, placed.len);
    }

    /// `base` が `form` の返していない写しか。
    ///
    /// # 契約
    /// - 後: 覚えていれば真 @test(placed_blocks_are_freed_once)
    #[must_use]
    pub fn holds(&self, form: Form, base: u32) -> bool {
        match form {
            Form::Narrow => self.blocks.contains_key(&base),
            Form::Wide => self.wide_blocks.contains_key(&base),
        }
    }

    /// `base` の写しを忘れる。
    ///
    /// # 契約
    /// - 後: 覚えていれば忘れて真、なければ偽 @test(placed_blocks_are_freed_once)
    pub fn freed(&mut self, form: Form, base: u32) -> bool {
        self.of_mut(form).remove(&base).is_some()
    }

    const fn of_mut(&mut self, form: Form) -> &mut BTreeMap<u32, u32> {
        match form {
            Form::Narrow => &mut self.blocks,
            Form::Wide => &mut self.wide_blocks,
        }
    }

    /// 子のプロセスが受け継ぐ環境: 同じ変数の並びで、写しの区画は無い。
    #[must_use]
    pub fn inherited(&self) -> Environment {
        Environment { vars: self.vars.clone(), blocks: BTreeMap::new(), wide_blocks: BTreeMap::new(), exotic: self.exotic.clone() }
    }

    /// 名前 `name` (大文字にして比べる) の変数。
    ///
    /// # 契約
    /// - 拒む: 持つバイトを UTF-16 にできなければ失敗の理由
    /// - 後: 大文字にした名前が同じ変数。無ければ `None` @test(the_blocks_and_values_follow_the_variables)
    pub fn find(&self, name: &[u16], code_page: CodePage) -> Result<Option<Entry>, &'static str> {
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
    /// - 後: その変数の値の ANSI のバイト。無ければ `None` @test(the_blocks_and_values_follow_the_variables)
    pub fn value(&self, name: &[u8], code_page: CodePage) -> Result<Option<Vec<u8>>, &'static str> {
        let name: Vec<u16> = name.iter().map(|&byte| u16::from(byte)).collect();
        Ok(self.find(&name, code_page)?.map(|found| found.value.bytes))
    }

    /// 名前 `name` の変数を消し、消した変数の名前を返す。
    fn remove(&mut self, name: &[u16], code_page: CodePage) -> Result<Option<Text>, &'static str> {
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
    /// - 拒む: 持つバイトを UTF-16 にできなければ失敗の理由
    /// - 後: 大文字にした名前が同じ変数は高々一つ @test(set_keeps_one_variable_per_folded_name)
    /// - 失敗: 変えうる self — 古い変数を消した後で止まる
    pub fn set(&mut self, name: Text, value: Option<Text>, code_page: CodePage) -> Result<(), &'static str> {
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
    fn entries(&self, code_page: CodePage) -> Result<Vec<Entry>, &'static str> {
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
    /// - 後: 変数ごとに `名前=値` と 0、最後にもう一つ 0 (変数が無ければ 0 が二つ) @test(the_blocks_and_values_follow_the_variables)
    pub fn block(&self, code_page: CodePage) -> Result<Vec<u8>, &'static str> {
        Ok(joined(self.entries(code_page)?.iter().map(|entry| (entry.name.bytes.as_slice(), entry.value.bytes.as_slice())), b'=', 0))
    }

    /// [`Environment::block`] の UTF-16 の並び。
    ///
    /// # 契約
    /// - 拒む: [`Environment::find`] の拒むもの
    /// - 後: 変数ごとに `名前=値` と 0、最後にもう一つ 0 @test(the_blocks_and_values_follow_the_variables)
    pub fn wide_block(&self, code_page: CodePage) -> Result<Vec<u16>, &'static str> {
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
