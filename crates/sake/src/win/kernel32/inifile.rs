//! 初期化ファイル (.ini) の関数: GetPrivateProfileStringA・GetPrivateProfileIntA (読む規則は下)、WritePrivateProfileStringA
//! (書く規則は [`write`])。
//!
//! Windows 実機 (808、guest/profile.golden) で測った規則:
//! - ファイルの名前に区切り (`\`・`/`) もドライブも無ければ Windows のディレクトリから探す (現在のディレクトリの
//!   ファイルは見つからない)。`.\名前` や完全な名前は CreateFileA と同じく読む。
//! - 行は CR LF で終わる (最後の行は終わりが無くてもよい)。`;` で始まる行は注釈、`=` の無い行は鍵でない。
//!   節の名前 (`[` と `]` の間)、鍵、値、引数の節と鍵の名前は前後の空白とタブを除く。値が同じ引用符 (`"` か `'`)
//!   で囲まれていれば外す (対にならない `"` は残す)。値は最初の `=` の後の全て。
//! - 節と鍵の名前は ASCII の大文字と小文字を区別しない。同じ名前の節は最初の一つだけを読み、同じ鍵は最初が勝つ。
//! - 答えた値は最後のエラーを 0 にする。既定の値を返すと (ファイルが在っても) ERROR_FILE_NOT_FOUND。既定の値は
//!   後ろの空白を除き、NULL なら空。入れ物に入らなければ `大きさ - 1` 文字と 0 を書いて `大きさ - 1` を返し、
//!   値なら ERROR_MORE_DATA、既定の値なら ERROR_FILE_NOT_FOUND。
//! - 鍵が NULL なら節の鍵 (重なりも含み、`=` の無い行と注釈は除く)、節が NULL なら全ての節の名前 (重なりも含む)
//!   を、それぞれ 0 で終えて並べ、最後にもう一つ 0 を置く。入れば最後の 0 を除いた長さで最後のエラーは 0、
//!   入らなければ `大きさ - 2` バイトまで並べて (名前の途中でも) 0 を二つ置き、`大きさ - 2` を返して ERROR_MORE_DATA。
//! - GetPrivateProfileIntA は値の符号 (`+`・`-`)、`0x` の 16 進、10 進の数字を数字でない文字まで読む
//!   (`42abc` は 42、数字の無い値は 0、4294967295 は 0xFFFFFFFF、負の数は 2 の補数)。空の値は既定の値で最後の
//!   エラーは 0、無ければ既定の値で ERROR_FILE_NOT_FOUND、在れば 0。
//!
//! 測っていない形 (Unicode のファイル、CR LF でない行の終わり、字下げした注釈や節、節の前の鍵、ASCII でない
//! 文字の大文字と小文字の照合、ASCII でない値を切ること、32 ビットを超える数、`0X`・`0o`・`0b` など) は
//! `Unsupported` で止める。

#[cfg(kani)]
mod proofs;
pub mod write;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::args::{DataLength, Number};
use kome::IoOutcome;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::host::HostPath;
use crate::run::CodePage;
use crate::svc::files::FileKey;
use crate::win::abi::{self, Guest};
use crate::win::leaf::called;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::Answered;
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{PathError, decode, resolve};
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use crate::win::{Pending, Reply, Whole, state};
use sake_cpu::exec::Access;

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetPrivateProfileStringA", get_private_profile_string_a),
    api!(Kernel32, "GetPrivateProfileIntA", get_private_profile_int_a),
    api!(Kernel32, "WritePrivateProfileStringA", write::write_private_profile_string_a),
];

/// 引数の名前と既定の値の長さの上限 (これより長い文字列は測っていない)。
const NAME_MOST: usize = 32_767;

/// 区切りの無いファイルの名前を探す Windows のディレクトリ (GetWindowsDirectoryA と同じ記憶域の道筋)。
const WINDOWS_DIR: &str = "Windows";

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

/// 問い合わせの種類。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Ask {
    /// GetPrivateProfileStringA。
    #[save(1)]
    Text {
        /// 節の名前 (NULL なら節の名前の一覧)。
        #[save(1)]
        section: Option<Vec<u16>>,
        /// 鍵 (NULL なら節の鍵の一覧)。
        #[save(2)]
        key: Option<Vec<u16>>,
        /// 既定の値 (後ろの空白を除いたもの)。
        #[save(3)]
        default: Vec<u16>,
        /// 入れ物の大きさ (1 以上)。
        #[save(4)]
        size: u32,
    },
    /// GetPrivateProfileIntA。
    #[save(2)]
    Number {
        /// 節の名前。
        #[save(1)]
        section: Vec<u16>,
        /// 鍵。
        #[save(2)]
        key: Vec<u16>,
        /// 既定の値。
        #[save(3)]
        default: u32,
    },
    /// WritePrivateProfileStringA (読み終えてから [`write`] が書く)。
    #[save(3)]
    Write {
        /// 節の名前。
        #[save(1)]
        section: Vec<u16>,
        /// 鍵 (NULL なら節を消す)。
        #[save(2)]
        key: Option<Vec<u16>>,
        /// 値 (NULL なら鍵を消す)。
        #[save(3)]
        value: Option<Vec<u16>>,
    },
}

/// 読み込み中のファイルへの問い合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Query {
    /// 関数の名前。
    #[save(1)]
    api: &'static Api,
    /// 問い合わせ。
    #[save(2)]
    ask: Ask,
    /// 答えを書く入れ物 (GetPrivateProfileIntA は 0)。
    #[save(3)]
    out: Va,
    /// ファイルと答えのコードページ。
    #[save(4)]
    code_page: CodePage,
}

/// 決まった答えと、入れ物へ書くバイト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 戻り値と最後のエラー。
    pub answered: Answered,
    /// 入れ物の先頭から書くバイト (GetPrivateProfileIntA は空)。
    pub bytes: Vec<u8>,
}

/// 前後を除く空白とタブ。
const fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09)
}

/// 前後の空白とタブを除く。
///
/// # 契約
/// - 後: 先頭と末尾の空白とタブを全て除いた、`units` の中の切れ端 @test(profile_lines_follow_the_measured_rules)
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn parse(text: &[u16]) -> Result<Vec<Section>, Kernel32Case> {
    if text.contains(&0) {
        return Err(Kernel32Case::ProfileNulInFile);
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
            return Err(Kernel32Case::ProfileBareLineFeed);
        };
        if line.contains(&0x0D) {
            return Err(Kernel32Case::ProfileBareCarriageReturn);
        }
        let trimmed = trim(line);
        match (line.first(), trimmed.first()) {
            (_, None) | (Some(0x3B), _) => {}
            (_, Some(0x3B)) => return Err(Kernel32Case::ProfileIndentedComment),
            (Some(0x5B), _) => {
                if line.len() < 2 || line.last() != Some(&0x5D) {
                    return Err(Kernel32Case::ProfileSectionUnclosed);
                }
                let name = trim(line.get(1..line.len().saturating_sub(1)).absent_default(Absent::PastEnd));
                if name.is_empty() || name.contains(&0x5D) {
                    return Err(Kernel32Case::ProfileSectionNameUnmeasured);
                }
                sections.push(Section { name: name.to_vec(), pairs: Vec::new() });
            }
            (_, Some(0x5B)) => return Err(Kernel32Case::ProfileIndentedSection),
            (_, Some(_)) => {
                let Some(section) = sections.last_mut() else { return Err(Kernel32Case::ProfileLineBeforeSection) };
                let Some(equals) = line.iter().position(|unit| *unit == 0x3D) else { continue };
                let (key, value) = (trim(line.get(..equals).absent_default(Absent::PastEnd)), trim(line.get(equals.saturating_add(1)..).absent_default(Absent::PastEnd)));
                if key.is_empty() {
                    return Err(Kernel32Case::ProfileEmptyKey);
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
pub fn same_name(a: &[u16], b: &[u16]) -> Result<bool, Kernel32Case> {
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
                if crate::host::fold_unit(*x) != crate::host::fold_unit(*y) {
                    return Ok(false);
                }
                unmeasured = true;
            }
        }
    }
    if unmeasured { Err(Kernel32Case::ProfileNonAsciiCase) } else { Ok(true) }
}

/// 名前 `name` の最初の節。
///
/// # 契約
/// - 拒む: `same_name` の拒む組 (探す途中の節まで) は `Unsupported` の種類
/// - 後: 名前が同じ最初の節、無ければ `None` @test(profile_lines_follow_the_measured_rules)
///
/// 篩型で絞らない: 切れ端はどの長さでも (探すだけ)
fn find_section<'a>(sections: &'a [Section], name: &[u16]) -> Result<Option<&'a Section>, Kernel32Case> {
    for section in sections {
        if same_name(&section.name, name)? {
            return Ok(Some(section));
        }
    }
    Ok(None)
}

/// 節 `section` の鍵 `key` の最初の組。
///
/// # 契約
/// - 拒む: `same_name` の拒む組 (探す途中の組まで) は `Unsupported` の種類
/// - 後: 鍵が同じ最初の組、無ければ `None` @test(profile_lines_follow_the_measured_rules)
///
/// 篩型で絞らない: 切れ端はどの長さでも (探すだけ)
fn find_pair<'a>(section: &'a Section, key: &[u16]) -> Result<Option<&'a Pair>, Kernel32Case> {
    for pair in &section.pairs {
        if same_name(&pair.key, key)? {
            return Ok(Some(pair));
        }
    }
    Ok(None)
}

/// 一つの文字列を大きさ `size` の入れ物に入れる。
///
/// # 契約
/// - 拒む: `size` が 0、または切るときにバイトに ASCII でない文字があれば (文字の途中を切る規則を測っていない) `Unsupported` の種類
/// - 後: 入れば `text` と 0 で長さと `fits`、入らなければ `size - 1` バイトと 0 で `size - 1` と `short` @kani(profile_fit_rules) @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
pub fn fit_text(text: &[u8], size: u32, fits: WinError, short: WinError) -> Result<Answer, Kernel32Case> {
    let room = host_len(size).checked_sub(1).ok_or(Kernel32Case::ProfileZeroSize)?;
    let (taken, error) = if text.len() <= room {
        (text, fits)
    } else if text.is_ascii() {
        (text.get(..room).absent_default(Absent::PastEnd), short)
    } else {
        return Err(Kernel32Case::ProfileTruncatedNonAscii);
    };
    let mut bytes = taken.to_vec();
    bytes.push(0);
    let value = u32::try_from(taken.len()).map_err(|_| Kernel32Case::ProfileZeroSize)?;
    Ok(Answer { answered: Answered { value, error }, bytes })
}

/// 名前の一覧を大きさ `size` の入れ物に入れる。
///
/// # 契約
/// - 拒む: 空の一覧、`size` が 2 より小さい、または切るときにバイトに ASCII でない文字があれば `Unsupported` の種類
/// - 後: 名前をそれぞれ 0 で終えて並べた列と最後の 0 が入ればそれを書いて列の長さ (名前を終える 0 を含み、最後の 0 を含めない) で最後のエラーは 0、入らなければ列の `size - 2` バイトと 0 を二つ書いて `size - 2` で ERROR_MORE_DATA @kani(profile_fit_rules) @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
pub fn fit_list(names: &[Vec<u8>], size: u32) -> Result<Answer, Kernel32Case> {
    if names.is_empty() {
        return Err(Kernel32Case::ProfileEmptyList);
    }
    let room = host_len(size).checked_sub(2).ok_or(Kernel32Case::ProfileListBufferUnder2)?;
    let mut joined = Vec::new();
    for name in names {
        joined.extend_from_slice(name);
        joined.push(0);
    }
    let (value, error) = if joined.len() <= room.saturating_add(1) {
        (joined.len(), WinError::SUCCESS)
    } else if joined.is_ascii() {
        joined.truncate(room);
        joined.push(0);
        (room, WinError::MORE_DATA)
    } else {
        return Err(Kernel32Case::ProfileTruncatedNonAscii);
    };
    let value = u32::try_from(value).map_err(|_| Kernel32Case::ProfileZeroSize)?;
    let mut bytes = joined;
    bytes.push(0);
    Ok(Answer { answered: Answered { value, error }, bytes })
}

/// GetPrivateProfileIntA の値の文字列を数にする。
///
/// # 契約
/// - 拒む: 符号と `0x` の組、数字の無い `0x`、`0X`・`0o`・`0O`・`0b`・`0B`、符号の後に数字が無い、絶対値が 32 ビットを超える値は `Unsupported` の種類
/// - 後: 符号 (`+`・`-`) の後の `0x` の 16 進か 10 進の数字を数字でない文字まで読んだ値 (負なら 2 の補数)。数字で始まらなければ 0 @kani(profile_int_rules) @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub fn parse_int(text: &[u16]) -> Result<u32, Kernel32Case> {
    let (negative, signed) = match text.first() {
        Some(0x2D) => (true, true),
        Some(0x2B) => (false, true),
        _ => (false, false),
    };
    let rest = if signed { text.get(1..).absent_default(Absent::PastEnd) } else { text };
    let (radix, digits) = match (rest.first(), rest.get(1)) {
        (Some(0x30), Some(0x78)) => {
            if signed {
                return Err(Kernel32Case::ProfileSignedHex);
            }
            (16, rest.get(2..).absent_default(Absent::PastEnd))
        }
        (Some(0x30), Some(0x58 | 0x6F | 0x4F | 0x62 | 0x42)) => return Err(Kernel32Case::ProfileIntBaseUnmeasured),
        _ => (10, rest),
    };
    let mut value: u32 = 0;
    let mut read = 0usize;
    for unit in digits {
        // 数字は ASCII の数字と英字だけ (char::to_digit は全角の数字を数字としない)。単位を一つずつ文字にしない。
        let Some(digit) = u8::try_from(*unit).ok().filter(u8::is_ascii).and_then(|byte| char::from(byte).to_digit(radix)) else { break };
        value = value.checked_mul(radix).and_then(|v| v.checked_add(digit)).ok_or(Kernel32Case::ProfileIntOverflow)?;
        read = read.saturating_add(1);
    }
    if read == 0 {
        if radix == 16 {
            return Err(Kernel32Case::ProfileHexWithoutDigits);
        }
        if signed {
            return Err(Kernel32Case::ProfileSignWithoutDigits);
        }
    }
    Ok(if negative { value.wrapping_neg() } else { value })
}

/// 名前の文字を既定の ANSI コードページのバイトにする。
fn bytes_of(units: &[u16], code_page: CodePage) -> Result<Vec<u8>, Kernel32Case> {
    ansi(units, code_page).ok_or(Kernel32Case::CharNotIn1252)
}

/// 節の並び `sections` (ファイルが無ければ `None`) で問い合わせ `ask` に答える。
///
/// # 契約
/// - 拒む: 無いファイルの節の名前の一覧、引用符で囲まれた値の GetPrivateProfileIntA、`same_name`・`fit_text`・`fit_list`・`parse_int` の拒むものは `Unsupported` の種類
/// - 後: 測った規則の戻り値・最後のエラー・入れ物のバイト (モジュールの説明) @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn answer(sections: Option<&[Section]>, ask: &Ask, code_page: CodePage) -> Result<Answer, Kernel32Case> {
    let found = |section: &[u16]| -> Result<Option<&Section>, Kernel32Case> { sections.map(|all| find_section(all, section)).absent(Absent::Omitted, Ok(None)) };
    match ask {
        Ask::Text { section: None, key: _, default: _, size } => {
            let Some(all) = sections else { return Err(Kernel32Case::ProfileSectionsOfMissingFile) };
            let names = all.iter().map(|section| bytes_of(&section.name, code_page)).collect::<Result<Vec<_>, _>>()?;
            fit_list(&names, *size)
        }
        Ask::Text { section: Some(section), key, default, size } => {
            let fallback = || fit_text(&bytes_of(default, code_page)?, *size, WinError::FILE_NOT_FOUND, WinError::FILE_NOT_FOUND);
            let Some(section) = found(section)? else { return fallback() };
            match key {
                None => {
                    let names = section.pairs.iter().map(|pair| bytes_of(&pair.key, code_page)).collect::<Result<Vec<_>, _>>()?;
                    fit_list(&names, *size)
                }
                Some(key) => match find_pair(section, key)? {
                    Some(pair) => fit_text(&bytes_of(&pair.value, code_page)?, *size, WinError::SUCCESS, WinError::MORE_DATA),
                    None => fallback(),
                },
            }
        }
        Ask::Number { section, key, default } => {
            let pair = match found(section)? {
                Some(section) => find_pair(section, key)?,
                None => None,
            };
            let answered = match pair {
                None => Answered { value: *default, error: WinError::FILE_NOT_FOUND },
                Some(pair) if pair.quoted => return Err(Kernel32Case::ProfileQuotedNumber),
                Some(pair) if pair.value.is_empty() => Answered { value: *default, error: WinError::SUCCESS },
                Some(pair) => Answered { value: parse_int(&pair.value)?, error: WinError::SUCCESS },
            };
            Ok(Answer { answered, bytes: Vec::new() })
        }
        // 書く問い合わせはここへ来ない ([`settled`] が先に分ける)。
        Ask::Write { .. } => Err(Kernel32Case::ProfileUnwritableText),
    }
}

/// ファイルの中身のバイトを節に分ける。
///
/// # 契約
/// - 拒む: Unicode の印 (UTF-16 か UTF-8 の BOM) で始まる中身、コードページで読めない列、`parse` の拒むものは `Unsupported` の種類
/// - 後: 既定の ANSI コードページで UTF-16 にした中身の `parse` @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn sections_of(data: &[u8], code_page: CodePage) -> Result<Vec<Section>, Kernel32Case> {
    if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) || data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Kernel32Case::ProfileUnicodeFile);
    }
    parse(&wide(data, code_page).ok_or(Kernel32Case::ProfileFileUnreadable)?)
}

/// 引数の文字列 (NULL は `None`) を読み、UTF-16 にする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Vec<u16>>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32) -> Result<Option<Vec<u16>>, End> {
    if at == 0 {
        return Ok(None);
    }
    let too_long = unsupported(api, Kernel32Case::ProfileArgumentTooLong);
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(at), NAME_MOST, too_long).or_unsupported(api, Kernel32Case::ProfileArgumentUnreadable)?;
    wide(&bytes, ctx.core().code_page).map(Some).ok_or_else(|| unsupported(api, Kernel32Case::ProfileArgumentUnreadable))
}

/// 節や鍵の名前の引数を読み、前後の空白とタブを除く。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Option<Vec<u16>>, End>)]
fn read_label(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32) -> Result<Option<Vec<u16>>, End> {
    let Some(text) = read_text(ctx, api, at)? else { return Ok(None) };
    let label = trim(&text);
    if label.is_empty() {
        return Err(unsupported(api, Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(label.to_vec()))
}

/// 初期化ファイルの名前を記憶域の道筋にする。
///
/// # 契約
/// - 拒む: NULL や読めない名前、ドライブだけ (`C:名前`) の名前、`resolve` の拒む名前は `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 区切りもドライブも無い名前は Windows のディレクトリの中、他は現在のディレクトリから `resolve` した道筋 @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<HostPath, End>)]
fn file_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<HostPath, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let too_long = unsupported(api, Kernel32Case::NameOverMaxPath);
    let bytes = abi::read_name(ctx.process(), ctx.env(), Va::new(name), super::path::MAX_PATH_CHARS, too_long).or_unsupported(api, Kernel32Case::ProfileArgumentUnreadable)?;
    let page = name_page(ctx);
    let refused = |error: PathError| match error {
        PathError::Guest(_) => unsupported(api, Kernel32Case::ProfileInvalidFileName),
        PathError::Unsupported(case) => unsupported(api, case),
    };
    let units = decode(&bytes, page).map_err(refused)?;
    let separated = units.iter().any(|unit| matches!(*unit, 0x5C | 0x2F));
    let drive = units.contains(&0x3A);
    let current = match (separated, drive) {
        (false, false) => HostPath::new(vec![crate::text::Wtf8::from(WINDOWS_DIR)]),
        (true, _) => ctx.dll().current_dir.clone(),
        (false, true) => return Err(unsupported(api, Kernel32Case::ProfileDriveRelativeName)),
    };
    resolve(&bytes, page, &current).map_err(refused)
}

/// 答えを入れ物へ書き、戻り値と最後のエラーにする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Answer) -> Result<Answered, End>)]
fn deliver(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: Va, answer: Answer) -> Result<Answered, End> {
    if !answer.bytes.is_empty() {
        abi::write_bytes(ctx.process(), ctx.env(), out, &answer.bytes).or_unsupported(api, Kernel32Case::ProfileBufferUnwritable)?;
    }
    Ok(answer.answered)
}

/// 問い合わせ `query` の、ファイルの中身 `data` (無ければ `None`) での答えを入れ物へ書く。
///
/// # 契約
/// - 拒む: `sections_of`・`answer`・`deliver` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 答えを書いた後の戻り値と最後のエラー @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Query, Option<&[u8]>) -> Result<Answered, End>)]
fn respond(ctx: &mut Ctx<'_, '_, Kernel32>, query: &Query, data: Option<&[u8]>) -> Result<Answered, End> {
    let sections = match data {
        Some(data) => Some(sections_of(data, query.code_page).map_err(|case| unsupported(query.api.name, case))?),
        None => None,
    };
    let reply = answer(sections.as_deref(), &query.ask, query.code_page).map_err(|case| unsupported(query.api.name, case))?;
    deliver(ctx, query.api.name, query.out, reply)
}

/// 問い合わせ `ask` のファイル `name` を開き、空でなければ読み込みを出して待ち、無いか空ならすぐ答える。
///
/// # 契約
/// - 拒む: `file_path` の拒む名前、無いの他の開けない理由 (途中の無い道筋、ディレクトリ、アクセスの拒否)、共有で開けないファイル、4 GiB を超えるファイル、kome の要求か待機を作れない (測っていない)、`respond` の拒むものは `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 無いファイルと空のファイルはすぐ答えを書いて戻り値と最後のエラー。他はファイルを開いたまま読み込みを出し、問い合わせを覚えてスレッドを止める @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる (ホストのファイルはプロセスの終わりに閉じる)
/// - 順序: ファイルの表に入れてから読み込みを出す @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Ask, Va) -> Result<Reply, End>)]
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, ask: Ask, out: Va) -> Result<Reply, End> {
    let path = file_path(ctx, api, name)?;
    let query = Query { api: called(crate::win::kernel32::TABLES, api)?, ask, out, code_page: ctx.core().code_page };
    let data: &[u8] = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().profile_reads.insert(io, query);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Profile, answer: None }));
        }
        Ok(Started::Missing) => {
            let answered = respond(ctx, &query, None)?;
            ctx.set_last_error(answered.error)?;
            return Ok(Reply::Return(answered.value));
        }
        Ok(Started::Empty) => &[],
        Err(Unstarted::NoDirectory | Unstarted::Unopenable) => return Err(unsupported(api, Kernel32Case::ProfileFileUnopenable)),
        Err(Unstarted::Shared) => return Err(unsupported(api, Kernel32Case::ProfileFileShared)),
        Err(Unstarted::TooLarge) => return Err(unsupported(api, Kernel32Case::ProfileFileTooLarge)),
        Err(Unstarted::NoResources) => return Err(unsupported(api, Kernel32Case::ProfileNoSystemResources)),
    };
    let answered = respond(ctx, &query, Some(data))?;
    ctx.set_last_error(answered.error)?;
    Ok(Reply::Return(answered.value))
}

/// 読み込みが終端した。中身で問い合わせに答えて入れ物へ書き、ファイルを閉じて、答えを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗や取消の終端、中身が短い (読む途中でファイルが変わった)、`respond` の拒むものは問い合わせの関数の `Unsupported`
/// - 後: 書いた答え (戻り値と最後のエラー)。ファイルは転送を終えて閉じる @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 問い合わせを外した後で止まる
/// - 順序: 入れ物へ書いてからファイルを閉じる @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, kome::IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    if matches!(ctx.dll().profile_writes.get(&io), Some(write::Stage::Done)) {
        if !matches!(outcome, IoOutcome::Done { .. }) {
            return Err(unsupported("WritePrivateProfileStringA", Kernel32Case::ProfileWriteFailed));
        }
        let IoOutcome::Done { transferred } = outcome else { return Err(state("終端していない書き込み")) };
        let now = crate::win::kernel32::stat::file_time(ctx);
        let (_, core, env) = ctx.parts();
        core.files.finish_writing(file, crate::svc::files::Length { len: transferred, now }, env.host);
        return Ok(Answered { value: 1, error: WinError::SUCCESS });
    }
    let query = ctx.dll_mut().profile_reads.remove(&io).ok_or(state("問い合わせの無い初期化ファイルの読み込み"))?;
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる初期化ファイルが表に無い"))?;
    if !matches!(outcome, IoOutcome::Done { .. }) {
        return Err(unsupported(query.api.name, Kernel32Case::ProfileReadFailed));
    }
    let Some(whole) = whole_bytes(outcome, expected, data)? else { return Err(unsupported(query.api.name, Kernel32Case::ProfileFileChanged)) };
    let transferred = expected;
    let answered = match (&query.ask, ctx.dll_mut().profile_writes.get_mut(&io)) {
        (Ask::Write { .. }, Some(write::Stage::Write { data, .. })) => {
            *data = write::contents(&query, whole)?;
            Answered { value: 1, error: WinError::SUCCESS }
        }
        (Ask::Write { .. }, _) => return Err(state("続きの無い初期化ファイルの書き込み")),
        (Ask::Text { .. } | Ask::Number { .. }, _) => respond(ctx, &query, Some(whole))?,
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, transferred, env.host);
    Ok(answered)
}

/// 入れ物 `out` (大きさ `size`) を確かめる。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32) -> Result<Va, End>)]
fn buffer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, out: u32, size: u32) -> Result<Va, End> {
    if out == 0 {
        return Err(unsupported(api, Kernel32Case::ProfileNullBuffer));
    }
    if size == 0 {
        return Err(unsupported(api, Kernel32Case::ProfileZeroSize));
    }
    let out = Va::new(out);
    abi::probe(ctx.process(), ctx.env(), out, host_len(size), Access::Write).or_unsupported(api, Kernel32Case::ProfileBufferUnwritable)?;
    Ok(out)
}

/// GetPrivateProfileStringA。
///
/// # 契約
/// - 拒む: `buffer`・`read_label`・`read_text`・`start` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の答え (モジュールの説明)。ファイルが在って空でなければ読み終えてから答える @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_private_profile_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, default, out, size, file): (Va, Va, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateProfileStringA";
    let out = buffer(ctx, API, out.get(), size.0)?;
    let section = read_label(ctx, API, section.get())?;
    let key = read_label(ctx, API, key.get())?;
    let default = read_text(ctx, API, default.get())?.absent_default(Absent::Omitted);
    // 既定の値は後ろの空白だけを除く (guest/profile.golden の missing_trail)。前の空白と後ろのタブは測っていない。
    let end = default.iter().rposition(|unit| *unit != 0x20).map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
    let kept = default.get(..end).absent_default(Absent::PastEnd);
    if matches!(kept.first(), Some(0x20 | 0x09)) || matches!(kept.last(), Some(0x09)) {
        return Err(unsupported(API, Kernel32Case::ProfileDefaultBlankUnmeasured));
    }
    let ask = Ask::Text { section, key, default: kept.to_vec(), size: size.0 };
    start(ctx, API, file.get(), ask, out)
}

/// GetPrivateProfileIntA。
///
/// # 契約
/// - 拒む: NULL の節か鍵 (測っていない)、`read_label`・`start` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の数と最後のエラー (モジュールの説明)。ファイルが在って空でなければ読み終えてから答える @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Number, Va)) -> Result<Reply, End>)]
fn get_private_profile_int_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, default, file): (Va, Va, Number, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateProfileIntA";
    let section = read_label(ctx, API, section.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    let key = read_label(ctx, API, key.get())?.ok_or_else(|| unsupported(API, Kernel32Case::ProfileNullName))?;
    start(ctx, API, file.get(), Ask::Number { section, key, default: default.0 }, Va::new(0))
}

#[cfg(test)]
mod tests {
    use super::{Ask, Kernel32Case, answer, parse, same_name, trim, unquote};
    use crate::run::CodePage;
    use crate::win::error::WinError;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn profile_lines_follow_the_measured_rules() {
        assert_eq!(trim(&units(" \tab c\t ")), units("ab c").as_slice());
        assert_eq!(unquote(&units("\"x\"")), (units("x").as_slice(), true));
        assert_eq!(unquote(&units("\"x")), (units("\"x").as_slice(), false));
        assert_eq!(same_name(&units("Main"), &units("mAIN")), Ok(true));
        assert_eq!(same_name(&units("Main"), &units("Mainx")), Ok(false));
        let sections = parse(&units("; c\r\n[ A ]\r\nk = \"v\" \r\nnone\r\n;h=1\r\nk=second\r\n[a]\r\nz=1\r\n[B]\r\nend=x")).unwrap_or_default();
        assert_eq!(sections.len(), 3);
        let text = |section: &str, key: &str, size: u32| answer(Some(&sections), &Ask::Text { section: Some(units(section)), key: Some(units(key)), default: units("d"), size }, CodePage::Western);
        assert_eq!(text("a", "K", 8).map(|a| (a.answered.value, a.answered.error, a.bytes)), Ok((1, WinError::SUCCESS, b"v\0".to_vec())));
        assert_eq!(text("a", "z", 8).map(|a| (a.answered.value, a.answered.error)), Ok((1, WinError::FILE_NOT_FOUND)));
        assert_eq!(text("B", "end", 8).map(|a| a.bytes), Ok(b"x\0".to_vec()));
        assert_eq!(parse(&units("[A]\nk=v")), Err(Kernel32Case::ProfileBareLineFeed));
        assert_eq!(parse(&units("k=v\r\n[A]")), Err(Kernel32Case::ProfileLineBeforeSection));
        assert_eq!(parse(&units(" [A]")), Err(Kernel32Case::ProfileIndentedSection));
        assert_eq!(parse(&units(" ;x")), Err(Kernel32Case::ProfileIndentedComment));
    }
}
