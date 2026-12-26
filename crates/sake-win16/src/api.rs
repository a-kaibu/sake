//! Windows 3.1 のシステムの DLL が見せる API の番号と名前。
//!
//! 16 ビットの実行ファイルは API をほとんど序数で import するので、どの API が要るかを人が読める形で答えるには番号の表が
//! 要る。表 (`api/names.tsv`) は Open Watcom の import ライブラリ (IMPDEF の記録) から番号と名前だけを取り出した。
//! Microsoft が配った MMSYSTEM.DLL と VER.DLL の名前の表とは、共にある 141 個の番号が全て一致した。

/// 番号の表。一行に、モジュール・序数・名前を、モジュールと序数の昇順に並べる。
const TABLE: &str = include_str!("api/names.tsv");

/// 一つの API。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// モジュールの名前 (大文字)。
    pub module: &'static str,
    /// 序数。
    pub ordinal: u16,
    /// 名前 (大文字)。
    pub name: &'static str,
}

/// 表の一行を読む。
///
/// # 契約
/// - 拒む: 三つの欄が無いか、序数が数でなければ `None`
/// - 後: 行の欄 @test(the_table_is_sorted_and_whole)
///
/// 篩型で絞らない: 行はどの長さでも (欄が無ければ None で返す)
fn row(line: &'static str) -> Option<Listed> {
    let (module, rest) = line.split_once('\t')?;
    let (ordinal, name) = rest.split_once('\t')?;
    match ordinal.parse::<u16>() {
        Ok(ordinal) => Some(Listed { module, ordinal, name }),
        Err(_) => None,
    }
}

/// モジュール `module` の序数 `ordinal` の API。モジュールの名前は大文字と小文字を分けない。
///
/// # 契約
/// - 拒む: 表に無ければ `None`
/// - 後: 番号が同じただ一つの行 @test(numbers_and_names_find_each_other)
///
/// 篩型で絞らない: 序数はどの値でも (無ければ None で返す)
#[must_use]
pub fn numbered(module: &[u8], ordinal: u16) -> Option<Listed> {
    for line in TABLE.lines() {
        if let Some(listed) = row(line)
            && listed.ordinal == ordinal
            && listed.module.as_bytes().eq_ignore_ascii_case(module)
        {
            return Some(listed);
        }
    }
    None
}

/// モジュール `module` の名前 `name` の API。どちらも大文字と小文字を分けない。
///
/// # 契約
/// - 拒む: 表に無ければ `None`
/// - 後: 名前が同じただ一つの行 @test(numbers_and_names_find_each_other)
///
/// 篩型で絞らない: 名前はどの長さでも (無ければ None で返す)
#[must_use]
pub fn named(module: &[u8], name: &[u8]) -> Option<Listed> {
    for line in TABLE.lines() {
        if let Some(listed) = row(line)
            && listed.name.as_bytes().eq_ignore_ascii_case(name)
            && listed.module.as_bytes().eq_ignore_ascii_case(module)
        {
            return Some(listed);
        }
    }
    None
}

/// 表にモジュール `module` の API があるか (Windows のシステムの DLL か)。
///
/// # 契約
/// - 後: 表に `module` の行があれば真 @test(numbers_and_names_find_each_other)
///
/// 篩型で絞らない: 名前はどの長さでも (無ければ偽)
#[must_use]
pub fn is_module(module: &[u8]) -> bool {
    TABLE.lines().filter_map(row).any(|listed| listed.module.as_bytes().eq_ignore_ascii_case(module))
}

#[cfg(test)]
mod tests;
