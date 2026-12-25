//! 名前: 参照するモジュール、import する名前、外へ見せる名前。
//!
//! どの表も長さ付きのバイト列で書かれる。文字の符号は書いた側の OEM/ANSI で決まり、ファイルには書かれていないので、
//! バイトのまま持つ。

use super::{Defect, NeError, Part};
use crate::cursor::Cursor;

/// 空でない名前 (ファイルのバイトのまま)。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(Box<[u8]>);

impl Name {
    /// 空でないことを確かめた名前。
    ///
    /// # 契約
    /// - 拒む: 空なら `Malformed(Name)`
    /// - 後: `bytes` と同じ名前 @test(a_written_file_reads_back)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 名前はどの長さでも (空なら Err で返す)
    #[flux_rs::spec(fn(&[u8]) -> Result<Name, NeError>)]
    pub(crate) fn new(bytes: &[u8]) -> Result<Name, NeError> {
        if bytes.is_empty() {
            return Err(NeError::Malformed(Defect::Name));
        }
        Ok(Name(bytes.into()))
    }

    /// 名前のバイト。
    ///
    /// # 契約
    /// - 後: 空でないバイト列 @test(a_written_file_reads_back)
    ///
    /// 篩型で絞らない: 中身は作るときに確かめた値のまま
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// 大文字と小文字を分けずに同じ名前か (Windows はモジュールと入口の名前をこう比べる)。
    ///
    /// # 契約
    /// - 後: ASCII の大文字と小文字だけを同じとみなして等しいか @test(names_match_without_case)
    ///
    /// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &[u8]) -> bool)]
    #[must_use]
    pub fn matches(&self, other: &[u8]) -> bool {
        self.0.eq_ignore_ascii_case(other)
    }
}

/// 名前の付いた入口の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    rows: Vec<(Name, u16)>,
}

impl Names {
    /// 名前 `name` の序数。残る名前を残らない名前より先に探す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 名前が (大文字と小文字を分けずに) 同じ最初の行の序数 @test(names_match_without_case)
    ///
    /// 篩型で絞らない: 名前はどの長さでも (無ければ None で返す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<u16>)]
    #[must_use]
    pub fn ordinal(&self, name: &[u8]) -> Option<u16> {
        for (known, ordinal) in &self.rows {
            if known.matches(name) {
                return Some(*ordinal);
            }
        }
        None
    }

    /// 全ての行 (名前と序数)。
    ///
    /// # 契約
    /// - 後: 残る名前、残らない名前の順の行 @test(a_written_file_reads_back)
    ///
    /// 篩型で絞らない: 行はファイルのまま
    #[flux_rs::spec(fn(&Self) -> &[(Name, u16)])]
    #[must_use]
    pub fn rows(&self) -> &[(Name, u16)] {
        &self.rows
    }
}

/// import する名前の表の、位置 `offset` の名前。
///
/// # 契約
/// - 拒む: 表の外なら `Truncated(Modules)`、空なら `Malformed(Name)`
/// - 後: 位置 `offset` の長さ付きの名前 @test(a_written_file_reads_back)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize, u16) -> Result<Name, NeError>)]
pub(super) fn imported(file: &[u8], table: usize, offset: u16) -> Result<Name, NeError> {
    let short = NeError::Truncated(Part::Modules);
    let Some(mut at) = Cursor::at(file, table.saturating_add(usize::from(offset))) else { return Err(short) };
    let Some(name) = at.counted() else { return Err(short) };
    Name::new(name)
}

/// 参照するモジュールの名前。
///
/// # 契約
/// - 拒む: 表か名前がファイルの外なら `Truncated(Modules)`、空の名前なら `Malformed(Name)`
/// - 後: `count` 個の名前 (番号の順) @test(a_written_file_reads_back)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置と数はどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize, u16, usize) -> Result<Vec<Name>, NeError>)]
pub(super) fn modules(file: &[u8], table: usize, count: u16, import_table: usize) -> Result<Vec<Name>, NeError> {
    let short = NeError::Truncated(Part::Modules);
    let Some(mut at) = Cursor::at(file, table) else { return Err(short) };
    let mut found = Vec::new();
    for _ in 0..count {
        let Some(offset) = at.word() else { return Err(short) };
        found.push(imported(file, import_table, offset)?);
    }
    Ok(found)
}

/// 名前と序数の並び一つ。空の名前で終わる。初めの行は、残る名前の表ではモジュールの名前、残らない名前の表では説明である。
///
/// # 契約
/// - 拒む: 終わりの印の前に切れれば `None`
/// - 後: 初めの行の名前 (表が空なら空)。残りの行を `rows` の後ろへ足す @test(a_written_file_reads_back)
/// - 変える: at, rows
///
/// 篩型で絞らない: 行はファイルのバイトのまま
#[flux_rs::spec(fn(&mut Cursor, &mut Vec<(Name, u16)>) -> Option<&[u8]>)]
fn listed<'a>(at: &mut Cursor<'a>, rows: &mut Vec<(Name, u16)>) -> Option<&'a [u8]> {
    let first = at.counted()?;
    if first.is_empty() {
        return Some(first);
    }
    at.word()?;
    loop {
        let text = at.counted()?;
        let Ok(name) = Name::new(text) else { return Some(first) };
        rows.push((name, at.word()?));
    }
}

/// モジュールの名前と、外へ見せる名前。
///
/// # 契約
/// - 拒む: 表が途中で終われば `Truncated(Names)`、モジュールの名前が無ければ `Malformed(Name)`
/// - 後: 残る名前の表の初めの名前と、二つの表の残りの行。残らない名前の表は長さが 0 なら無い @test(a_written_file_reads_back)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize, u32, u16) -> Result<(Name, Names), NeError>)]
pub(super) fn exported(file: &[u8], resident: usize, nonresident_at: u32, nonresident_len: u16) -> Result<(Name, Names), NeError> {
    let short = NeError::Truncated(Part::Names);
    let mut rows = Vec::new();
    let Some(mut at) = Cursor::at(file, resident) else { return Err(short) };
    let Some(module) = listed(&mut at, &mut rows) else { return Err(short) };
    if nonresident_len != 0 {
        let Ok(start) = usize::try_from(nonresident_at) else { return Err(short) };
        let Some(mut at) = Cursor::at(file, start) else { return Err(short) };
        let Some(bytes) = at.bytes(usize::from(nonresident_len)) else { return Err(short) };
        let Some(mut at) = Cursor::at(bytes, 0) else { return Err(short) };
        if listed(&mut at, &mut rows).is_none() {
            return Err(short);
        }
    }
    Ok((Name::new(module)?, Names { rows }))
}

#[cfg(test)]
impl Names {
    /// 行から作る (試験だけ)。
    pub(super) const fn from_rows(rows: Vec<(Name, u16)>) -> Names {
        Names { rows }
    }
}
