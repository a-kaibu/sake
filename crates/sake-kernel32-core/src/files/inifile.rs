//! 初期化ファイル (.ini) の中身の読み方と書き方。
//!
//! Windows 実機 (808、guest/profile.golden。W 版と Unicode の印は Windows の CI の guest/profilew.golden) で測った規則:
//! - ファイルの名前に区切り (`\`・`/`) もドライブも無ければ Windows のディレクトリから探す (現在のディレクトリの
//!   ファイルは見つからない)。`.\名前` や完全な名前は CreateFileA と同じく読む。
//! - 行は CR LF で終わる (最後の行は終わりが無くてもよい)。`;` で始まる行は注釈、`=` の無い行は鍵でない。
//!   節の名前 (`[` と `]` の間)、鍵、値、引数の節と鍵の名前は前後の空白とタブを除く。値が同じ引用符 (`"` か `'`)
//!   で囲まれていれば外す (対にならない `"` は残す)。値は最初の `=` の後の全て。
//! - 節と鍵の名前は ASCII の大文字と小文字を区別しない。同じ名前の節は最初の一つだけを読み、同じ鍵は最初が勝つ。
//! - 答えた値は最後のエラーを 0 にする。既定の値を返すと (ファイルが在っても) ERROR_FILE_NOT_FOUND。既定の値は
//!   後ろの空白を除き、NULL なら空。長さが `大きさ - 1` 以上なら `大きさ - 1` 文字と 0 を書いて `大きさ - 1` を返し、
//!   値なら ERROR_MORE_DATA (ちょうど入る値も)、既定の値なら ERROR_FILE_NOT_FOUND。
//! - 鍵が NULL なら節の鍵 (重なりも含み、`=` の無い行と注釈は除く)、節が NULL なら全ての節の名前 (重なりも含む)
//!   を、それぞれ 0 で終えて並べ、最後にもう一つ 0 を置く。並べた長さが `大きさ - 2` 以下なら最後の 0 を除いた長さで
//!   最後のエラーは 0、超えれば `大きさ - 2` 文字まで並べて (名前の途中でも) 0 を二つ置き、`大きさ - 2` を返して ERROR_MORE_DATA。
//! - GetPrivateProfileIntA は値の符号 (`+`・`-`)、`0x` の 16 進、10 進の数字を数字でない文字まで読む
//!   (`42abc` は 42、数字の無い値は 0、4294967295 は 0xFFFFFFFF、負の数は 2 の補数)。空の値は既定の値で最後の
//!   エラーは 0、無ければ既定の値で ERROR_FILE_NOT_FOUND、在れば 0。引用符で囲んだ数は引用符を外して読む。
//! - 最初の節の前の行は読まない (書き換えは残す)。節の無いファイルの節の一覧は長さ 0 で最後のエラー 0。
//! - 無いファイルの節の一覧は既定の値を返す (GetPrivateProfileSectionNames は空の値なので 0 を一つ書いて 0。最後のエラーは
//!   ERROR_FILE_NOT_FOUND。Windows の CI の guest/profnames.golden)。
//! - UTF-16LE の印 (FF FE) で始まるファイルは UTF-16 として読み書きする。印だけのファイルに書き足すと、印の後に
//!   空の行を置く。UTF-8 の印はただのバイトで、その行は節にならない。
//! - W 版の名前は、印の無いファイルではコードページの最も近い文字にしてから照合し、書く。
//!
//! 測っていない形 (UTF-16BE のファイル、CR LF でない行の終わり、字下げした注釈や節、ASCII でない
//! 文字の大文字と小文字の照合、932 で ASCII でない値を切ること、32 ビットを超える数、`0X`・`0o`・`0b` など) は
//! `Unsupported` で止める。

use sake_num::{Absent, OrAbsent as _, host_len};

pub mod answer;
mod write;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub use self::write::{Change, rewrite};

/// 測っていない形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// NUL を含むファイル。
    NulInFile,
    /// CR の無い行の終わり。
    BareLineFeed,
    /// 行の途中の CR。
    BareCarriageReturn,
    /// 字下げした注釈。
    IndentedComment,
    /// `]` で終わらない節の行。
    SectionUnclosed,
    /// 空か `]` を含む節の名前。
    SectionNameUnmeasured,
    /// 字下げした節の行。
    IndentedSection,
    /// 名前の無い鍵。
    EmptyKey,
    /// ASCII でない文字の大文字と小文字だけが違う名前。
    NonAsciiCase,
    /// 大きさ 0 の入れ物。
    ZeroSize,
    /// 932 で ASCII でない文字を含む値を切ること。
    TruncatedNonAscii,
    /// 名前の無い一覧。
    EmptyList,
    /// 2 バイトに足りない入れ物への一覧。
    ListBufferUnder2,
    /// 符号の付いた 16 進。
    SignedHex,
    /// `0X`・`0o`・`0b` の数。
    IntBaseUnmeasured,
    /// 32 ビットを超える数。
    IntOverflow,
    /// 数字の無い `0x`。
    HexWithoutDigits,
    /// 数字の無い符号。
    SignWithoutDigits,
}

/// 一つの節。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// 名前 (前後の空白とタブを除いたもの)。
    pub name: Vec<u16>,
    /// 鍵と値の組 (ファイルの順)。
    pub pairs: Vec<Pair>,
}

/// 鍵と値の組。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 鍵 (前後の空白とタブを除いたもの)。
    pub key: Vec<u16>,
    /// 値 (前後の空白とタブと、囲む引用符を除いたもの)。
    pub value: Vec<u16>,
    /// 値が引用符で囲まれていたか。
    pub quoted: bool,
}

/// 入れ物へ書く単位 (A 版はバイト、W 版は UTF-16) と、書いた長さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fitted<T> {
    /// 入れ物の先頭から書く単位 (終わりの 0 を含む)。
    pub units: Vec<T>,
    /// 関数の答える長さ。
    pub len: u32,
    /// 入れ物に余裕があったか (偽なら切ったとして答える)。
    pub whole: bool,
}

/// 前後を除く空白とタブ。
const fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09)
}

/// 前後の空白とタブを除く。
///
/// # 契約
/// - 後: 先頭と末尾の空白とタブを全て除いた、`units` の中の切れ端 @test(profile_lines_follow_the_measured_rules)
#[must_use]
pub fn trim(units: &[u16]) -> &[u16] {
    let start = units.iter().position(|unit| !blank(*unit)).absent(Absent::NotFound, units.len());
    let end = units.iter().rposition(|unit| !blank(*unit)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, start);
    units.get(start..end).absent_default(Absent::PastEnd)
}

/// 値を囲む同じ引用符を外す。
///
/// # 契約
/// - 後: 2 文字以上で先頭と末尾が同じ `"` か `'` なら、それを外した中身と真。他はそのままと偽 @test(profile_lines_follow_the_measured_rules)
#[must_use]
pub fn unquote(units: &[u16]) -> (&[u16], bool) {
    match (units.first(), units.last(), units.get(1..units.len().saturating_sub(1))) {
        (Some(first), Some(last), Some(inner)) if units.len() >= 2 && first == last && matches!(*first, 0x22 | 0x27) => (inner, true),
        _ => (units, false),
    }
}

/// ファイルの中身 (UTF-16 にしたもの) を節に分ける。
///
/// # 契約
/// - 拒む: NUL、CR LF でない行の終わり (LF だけ、CR だけ)、字下げした注釈や節、`]` で終わらない節の行、空の節の名前か `]` を含む名前、空の鍵、最初の節の前の鍵や `=` の無い行は `Unsupported` の種類
/// - 後: 測った規則の節の並び (重なる名前も全て、ファイルの順) @test(profile_lines_follow_the_measured_rules) @test(sake::guests profile::the_default_host_matches_windows)
pub fn parse(text: &[u16]) -> Result<Vec<Section>, Refusal> {
    if text.contains(&0) {
        return Err(Refusal::NulInFile);
    }
    let mut sections: Vec<Section> = Vec::new();
    let lines: Vec<&[u16]> = text.split(|unit| *unit == 0x0A).collect();
    let count = lines.len();
    for (index, &raw) in lines.iter().enumerate() {
        let last = index.saturating_add(1) == count;
        let line = if last {
            raw
        } else if raw.last() == Some(&0x0D) {
            raw.get(..raw.len().saturating_sub(1)).absent_default(Absent::PastEnd)
        } else {
            return Err(Refusal::BareLineFeed);
        };
        if line.contains(&0x0D) {
            return Err(Refusal::BareCarriageReturn);
        }
        let trimmed = trim(line);
        match (line.first(), trimmed.first()) {
            (_, None) | (Some(0x3B), _) => {}
            (_, Some(0x3B)) => return Err(Refusal::IndentedComment),
            (Some(0x5B), _) => {
                if line.len() < 2 || line.last() != Some(&0x5D) {
                    return Err(Refusal::SectionUnclosed);
                }
                let name = trim(line.get(1..line.len().saturating_sub(1)).absent_default(Absent::PastEnd));
                if name.is_empty() || name.contains(&0x5D) {
                    return Err(Refusal::SectionNameUnmeasured);
                }
                sections.push(Section { name: name.to_vec(), pairs: Vec::new() });
            }
            (_, Some(0x5B)) => return Err(Refusal::IndentedSection),
            (_, Some(_)) => {
                let Some(section) = sections.last_mut() else { continue };
                let Some(equals) = line.iter().position(|unit| *unit == 0x3D) else { continue };
                let (key, value) = (trim(line.get(..equals).absent_default(Absent::PastEnd)), trim(line.get(equals.saturating_add(1)..).absent_default(Absent::PastEnd)));
                if key.is_empty() {
                    return Err(Refusal::EmptyKey);
                }
                let (value, quoted) = unquote(value);
                section.pairs.push(Pair { key: key.to_vec(), value: value.to_vec(), quoted });
            }
        }
    }
    Ok(sections)
}

/// 節や鍵の名前が同じか。
///
/// # 契約
/// - 拒む: ASCII の大文字と小文字の違いの他に、NTFS の大文字の表でだけ同じになる組があれば (ASCII でない文字の照合は測っていない) `Unsupported` の種類
/// - 後: 長さが同じで、どの位置も同じ単位か ASCII の大文字と小文字の違いだけなら真 @test(profile_lines_follow_the_measured_rules) @kani(profile_names_match_ascii_case)
pub fn same_name(a: &[u16], b: &[u16]) -> Result<bool, Refusal> {
    if a.len() != b.len() {
        return Ok(false);
    }
    let mut unmeasured = false;
    for (x, y) in a.iter().zip(b) {
        if x == y {
            continue;
        }
        match (u8::try_from(*x), u8::try_from(*y)) {
            (Ok(p), Ok(q)) if p.is_ascii() && q.is_ascii() => {
                if !p.eq_ignore_ascii_case(&q) {
                    return Ok(false);
                }
            }
            _ => {
                if crate::ctype::upper(*x) != crate::ctype::upper(*y) {
                    return Ok(false);
                }
                unmeasured = true;
            }
        }
    }
    if unmeasured { Err(Refusal::NonAsciiCase) } else { Ok(true) }
}

/// 名前 `name` の最初の節。
///
/// # 契約
/// - 拒む: `same_name` の拒む組 (探す途中の節まで) は `Unsupported` の種類
/// - 後: 名前が同じ最初の節、無ければ `None` @test(profile_lines_follow_the_measured_rules)
pub fn find_section<'a>(sections: &'a [Section], name: &[u16]) -> Result<Option<&'a Section>, Refusal> {
    for section in sections {
        if same_name(&section.name, name)? {
            return Ok(Some(section));
        }
    }
    Ok(None)
}

impl Section {
    /// 鍵 `key` の最初の組。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 鍵が同じ最初の組 @test(profile_lines_follow_the_measured_rules)
    pub fn pair(&self, key: &[u16]) -> Result<Option<&Pair>, Refusal> {
        for pair in &self.pairs {
            if same_name(&pair.key, key)? {
                return Ok(Some(pair));
            }
        }
        Ok(None)
    }
}

/// 一つの文字列を大きさ `size` の入れ物に入れる。
///
/// # 契約
/// - 拒む: `size` が 0 なら [`Refusal::ZeroSize`]
/// - 後: 入る分の `text` と 0。長さが `size - 1` より短ければ余裕があり、それ以上なら (ちょうど入っても) 切ったとして答える @kani(profile_fit_rules)
pub fn fit_text<T: Copy + Default>(text: &[T], size: u32) -> Result<Fitted<T>, Refusal> {
    let room = host_len(size).checked_sub(1).ok_or(Refusal::ZeroSize)?;
    let taken = text.get(..room.min(text.len())).absent_default(Absent::PastEnd);
    let mut units = taken.to_vec();
    units.push(T::default());
    let len = u32::try_from(taken.len()).map_err(|_| Refusal::ZeroSize)?;
    Ok(Fitted { units, len, whole: text.len() < room })
}

/// 名前の一覧を大きさ `size` の入れ物に入れる。
///
/// # 契約
/// - 拒む: 名前があって `size` が 2 より小さければ [`Refusal::ListBufferUnder2`]
/// - 後: 名前をそれぞれ 0 で終えて並べた列が `size - 2` 以下ならそれと最後の 0 を書いて列の長さ (名前を終える 0 を含み、最後の 0 を含めない)、超えれば列の `size - 2` 単位と 0 を二つ書いて `size - 2`。名前が無ければ 0 を一つ書いて 0 @kani(profile_fit_rules) @test(sake::guests profilew::the_default_host_matches_windows)
pub fn fit_list<T: Copy + Default>(names: &[Vec<T>], size: u32) -> Result<Fitted<T>, Refusal> {
    if names.is_empty() {
        return Ok(Fitted { units: vec![T::default()], len: 0, whole: true });
    }
    let room = host_len(size).checked_sub(2).ok_or(Refusal::ListBufferUnder2)?;
    let mut joined = Vec::new();
    for name in names {
        joined.extend_from_slice(name);
        joined.push(T::default());
    }
    let whole = joined.len() <= room;
    if !whole {
        joined.truncate(room);
        joined.push(T::default());
    }
    let len = u32::try_from(if whole { joined.len() } else { room }).map_err(|_| Refusal::ZeroSize)?;
    joined.push(T::default());
    Ok(Fitted { units: joined, len, whole })
}

/// GetPrivateProfileIntA の値の文字列を数にする。
///
/// # 契約
/// - 拒む: 符号と `0x` の組、数字の無い `0x`、`0X`・`0o`・`0O`・`0b`・`0B`、符号の後に数字が無い、絶対値が 32 ビットを超える値は `Unsupported` の種類
/// - 後: 符号 (`+`・`-`) の後の `0x` の 16 進か 10 進の数字を数字でない文字まで読んだ値 (負なら 2 の補数)。数字で始まらなければ 0 @kani(profile_int_rules) @test(sake::guests profile::the_default_host_matches_windows)
pub fn parse_int(text: &[u16]) -> Result<u32, Refusal> {
    let (negative, signed) = match text.first() {
        Some(0x2D) => (true, true),
        Some(0x2B) => (false, true),
        _ => (false, false),
    };
    let rest = if signed { text.get(1..).absent_default(Absent::PastEnd) } else { text };
    let (radix, digits) = match (rest.first(), rest.get(1)) {
        (Some(0x30), Some(0x78)) => {
            if signed {
                return Err(Refusal::SignedHex);
            }
            (16, rest.get(2..).absent_default(Absent::PastEnd))
        }
        (Some(0x30), Some(0x58 | 0x6F | 0x4F | 0x62 | 0x42)) => return Err(Refusal::IntBaseUnmeasured),
        _ => (10, rest),
    };
    let mut value: u32 = 0;
    let mut read = 0usize;
    for unit in digits {
        // 数字は ASCII の数字と英字だけ (char::to_digit は全角の数字を数字としない)。単位を一つずつ文字にしない。
        let Some(digit) = u8::try_from(*unit).ok().filter(u8::is_ascii).and_then(|byte| char::from(byte).to_digit(radix)) else { break };
        value = value.checked_mul(radix).and_then(|v| v.checked_add(digit)).ok_or(Refusal::IntOverflow)?;
        read = read.saturating_add(1);
    }
    if read == 0 {
        if radix == 16 {
            return Err(Refusal::HexWithoutDigits);
        }
        if signed {
            return Err(Refusal::SignWithoutDigits);
        }
    }
    Ok(if negative { value.wrapping_neg() } else { value })
}
