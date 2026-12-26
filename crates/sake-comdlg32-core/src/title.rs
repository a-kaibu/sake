//! GetFileTitle の見せる名前の範囲 (guest/filetitle.h で測った決まり)。

use sake_num::{Absent, OrAbsent};
use core::ops::Range;

/// 名前の範囲を決めない道筋の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 測った長さの上限を越える。
    LongPath,
    /// `X:\` からでも相対でもないか、空か `.` だけの部分か他の `:` がある。
    OtherPathForm,
}

/// 測った相対の道筋の長さの上限。
const LONGEST_RELATIVE: usize = 256;
/// 測った、根のドライブからの道筋の長さの上限 (MAX_PATH から終わりの 0 を除く)。
const LONGEST_ROOTED: usize = 259;
/// `\`。
const BACKSLASH: u16 = 0x5C;
/// `:`。
const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// `*`。
const STAR: u16 = 0x2A;
/// 見せない拡張子 (808 の HKEY_CLASSES_ROOT で NeverShowExt を持つ種類の拡張子の全て、小文字)。
const HIDDEN: [&[u8]; 14] = [
    b".accountpicture-ms", b".appref-ms", b".desklink", b".library-ms", b".lnk", b".mapimail", b".mydocs", b".pif", b".scf", b".search-ms", b".searchconnector-ms", b".url",
    b".website", b".zfsendtotarget",
];

/// 道筋 `path` の `i` 番目の単位 (終わりの後ろは 0)。
///
/// # 契約
/// - 後: 列の中ならその単位、外なら 0 @kani(file_title_parts)
///
/// 篩型で絞らない: 位置はどの値でも (列の外は 0)
fn unit_at(path: &[u16], i: usize) -> u16 {
    path.get(i).copied().absent(Absent::PastEnd, 0)
}

/// 道筋の最後の部分の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// 名前の始まり。
    pub from: usize,
    /// 拡張子の `.` (無ければ `from`)。
    pub dot: usize,
    /// 名前の終わり。
    pub end: usize,
}

impl Parts {
    /// 道筋 `path` の見せる名前の範囲。
    ///
    /// # 契約
    /// - 後: 名前の初めでない [`HIDDEN`] の拡張子を除いた名前 @test(sake::guests filetitlew::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (列の外は空)
    #[must_use]
    pub fn shown(self, path: &[u16]) -> Range<usize> {
        let extension = path.get(self.dot..self.end).absent_default(Absent::PastEnd);
        self.from..if self.dot > self.from && hidden(extension) { self.dot } else { self.end }
    }
}

/// 道筋 `path` の最後の部分の名前の、始まりと、拡張子の `.` (無ければ始まり) と、終わり。
///
/// # 契約
/// - 拒む: `X:\` からでも相対でもない道筋、空か `.` だけの部分か他の `:` のある道筋は `OtherPathForm`、長さの上限を越えれば
///   `LongPath`
/// - 後: 最後の `\` の後ろ (終わりの `\` 一つは除く)。`\` で終わらない相対の道筋は、`*` のすぐ後でない終わりの `.` を除く。拡張子は名前の最後の `.` から @kani(file_title_parts) @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
pub fn title_parts(path: &[u16]) -> Result<Parts, Refusal> {
    let letter = u8::try_from(unit_at(path, 0)).is_ok_and(|byte| byte.is_ascii_alphabetic());
    let rooted = letter && unit_at(path, 1) == COLON && unit_at(path, 2) == BACKSLASH;
    if path.len() > if rooted { LONGEST_ROOTED } else { LONGEST_RELATIVE } {
        return Err(Refusal::LongPath);
    }
    let mut from = if rooted { 3 } else { 0 };
    let mut end = path.len();
    // 今の部分に `.` でない単位があるか。
    let mut named = false;
    let mut i = from;
    while i < path.len() {
        match unit_at(path, i) {
            COLON => return Err(Refusal::OtherPathForm),
            BACKSLASH => {
                if !named {
                    return Err(Refusal::OtherPathForm);
                }
                if i.saturating_add(1) == path.len() {
                    end = i;
                } else {
                    from = i.saturating_add(1);
                    named = false;
                }
            }
            DOT => {}
            _ => named = true,
        }
        i = i.saturating_add(1);
    }
    if !named {
        return Err(Refusal::OtherPathForm);
    }
    if !rooted && end == path.len() {
        while end > from && unit_at(path, end.saturating_sub(1)) == DOT && !(end >= 2 && unit_at(path, end.saturating_sub(2)) == STAR) {
            end = end.saturating_sub(1);
        }
    }
    let mut dot = end;
    while dot > from {
        dot = dot.saturating_sub(1);
        if unit_at(path, dot) == DOT {
            break;
        }
    }
    Ok(Parts { from, dot, end })
}

/// 拡張子 `extension` (`.` から) が [`HIDDEN`] のどれか (大小はどちらでも) か。
///
/// # 契約
/// - 後: 表のどれかと、ASCII の大小の他は同じなら真 @kani(file_title_hidden) @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列はどの長さでも (比べるだけ)
#[must_use]
pub fn hidden(extension: &[u16]) -> bool {
    HIDDEN.iter().any(|known| known.len() == extension.len() && known.iter().zip(extension).all(|(&known, &unit)| u8::try_from(unit).is_ok_and(|byte| byte.to_ascii_lowercase() == known)))
}

/// 道筋 `path` の見せる名前と、名前が道筋の終わりまで続くか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 見せる名前の単位。
    pub name: Vec<u16>,
    /// 終わりの `\`・`.`・見せない拡張子を除かずに、道筋の終わりまで続くか。
    pub whole: bool,
}

/// 道筋 `path` の見せる名前。
///
/// # 契約
/// - 拒む: [`title_parts`] の拒む道筋
/// - 後: [`Parts::shown`] の範囲の単位 @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
pub fn shown_name(path: &[u16]) -> Result<Shown, Refusal> {
    title_parts(path).map(|parts| {
        let span = parts.shown(path);
        let whole = span.end == path.len();
        Shown { name: path.get(span).absent_default(Absent::PastEnd).to_vec(), whole }
    })
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
