//! Win32 のファイル名から、記憶域の根からの道筋を作る。
//!
//! 扱うのは、現在のディレクトリからの相対名と `C:\` からの絶対名である。名前のバイトは既定の ANSI
//! コードページで読む: 932 では Shift_JIS の文字にし (2 バイト目の 0x5C は区切りでない)、1252 では
//! ASCII だけを扱う。932 の読み方は日本語版 Windows 実機の出力 (guest/sjispath.ja-golden) に合わせる:
//! 変換できない組は MultiByteToWideChar のフラグ無しと同じ U+30FB に置き換え、名前の終わりの先頭の
//! バイトだけの文字は捨てる。
//! ドライブは `C:` だけで、`C:\` が記憶域の根に対応する。相対名と `C:名前` (現在のディレクトリは常に C: に
//! あるので、ドライブごとの現在のディレクトリは現在のディレクトリ) は現在のディレクトリ (SetCurrentDirectoryA で
//! 移る。始めは `C:\`) から読む (guest/curdir.golden)。それ以外の形は、エラーコードが
//! 決まっているものはそれを、決めていないものは対応範囲の外であることを返す。

use sake_kernel32_core::files::name::{BACKSLASH, separator};
use sake_num::{Absent, OrAbsent as _};
use sake::win::cases::Kernel32Case;
use sake::host::HostPath;
use sake::text::{Wide, Wtf8};
use sake::run::CodePage;
use sake::win::kernel32::codepage::cp932::{Encoded, encode};
use sake::win::kernel32::codepage::{western, western_fit};
use sake::win::kernel32::names::NamePage;
use sake::win::error::WinError;
use sake::win::kernel32::path::{COLON, DOT, MAX_PART_UNITS, MAX_PATH_CHARS, PathError, QUESTION, SPACE, STAR, decode, forbidden, resolve_units, within_max_path};

/// ASCII の文字の単位の並び。
///
/// # 契約
/// - 後: 各々のバイトを単位にした並び @test(names_fold_dots_like_the_model)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
fn ascii_units(text: &[u8]) -> Vec<u16> {
    text.iter().map(|byte| u16::from(*byte)).collect()
}

/// Windows 実機で無いと測ったデバイスの名前 (SoftICE などのデバッガと監視の道具のドライバー、guest/devopen.golden・
/// guest/devshare.golden)。ASCII の大文字で書く。
const ABSENT_DEVICES: [&[u8]; 12] = [b"SICE", b"NTICE", b"SIWVID", b"SIWDEBUG", b"ICEEXT", b"DBXSTAND", b"EXSTAND", b"TRW", b"FILEVXD", b"FILEMON", b"REGVXD", b"REGMON"];

/// 名前 `name` がデバイスの名前空間 (`\\.\`、区切りは `\` か `/`) の、Windows 実機で無いと測ったデバイスか。
///
/// # 契約
/// - 後: 区切り二つと `.` と区切りの後が [`ABSENT_DEVICES`] のどれか (ASCII の大文字と小文字を区別しない) なら真 @test(sake::guests devopen::the_default_host_matches_windows) @test(sake::guests devshare::the_default_host_matches_windows) @kani(absent_device_names)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[must_use]
pub fn absent_device(name: &[u8]) -> bool {
    // 残りの切れ端の型紙 (`[first, second, b'.', third, rest @ ..]`) は Flux が扱えないので、位置で読む。
    let separator = |byte: u8| byte == b'\\' || byte == b'/';
    let (Some(&first), Some(&second), Some(&dot), Some(&third), Some(rest)) = (name.first(), name.get(1), name.get(2), name.get(3), name.get(4..)) else { return false };
    separator(first) && separator(second) && dot == b'.' && separator(third) && ABSENT_DEVICES.iter().any(|device| device.eq_ignore_ascii_case(rest))
}

/// UTF-16 の名前 `text` (W 版の関数) を、現在のディレクトリ `current` から解釈する。名前は単位の並びのまま
/// 読み、対になっていないサロゲートもそのまま名前の一部にする (guest/lonename.golden)。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND。他は `resolve` と同じ
/// - 後: `resolve` と同じ部分の並び (A 版の関数は名前を UTF-16 にしてから W 版と同じに読む) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests lonename::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests widefiles::the_default_host_matches_windows)
pub fn resolve_wide(text: &Wide, current: &HostPath) -> Result<HostPath, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    resolve_units(text.units(), current)
}

/// 区切りで終わる検索の名前の、答えを測った最後の部分の長さの上限 (255 単位の部分の後の区切りは別のエラーになる)。
const MEASURED_PART_UNITS: usize = 247;

/// UTF-16 の単位の並び `text` を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: そのコードページに無い文字 (サロゲートを含む) は扱わない (最も近い文字への置き換えは測っていない)
/// - 後: 932 は WideCharToMultiByte(932, WC_NO_BEST_FIT_CHARS) と同じバイト、1252 は表のそのままの対応 @test(shift_jis_names_decode_like_windows) @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 単位はどの値でも (読み書きするか返すだけ)
pub fn encode_units(text: &[u16], code_page: CodePage) -> Result<Vec<u8>, PathError> {
    let mut out = Vec::with_capacity(text.len());
    for &unit in text {
        match code_page {
            CodePage::Western => out.push(western(unit).ok_or(PathError::Unsupported(Kernel32Case::CharNotIn1252))?),
            CodePage::Japanese => {
                if sake::text::is_surrogate(u32::from(unit)) {
                    return Err(PathError::Unsupported(Kernel32Case::CharOutsideBmp));
                }
                match encode(unit, false) {
                    Encoded::One(byte) => out.push(byte),
                    Encoded::Two(lead, trail) => out.extend([lead, trail]),
                    Encoded::Default => return Err(PathError::Unsupported(Kernel32Case::CharNotIn932)),
                }
            }
        }
    }
    Ok(out)
}

/// 返す名前の UTF-16 の単位の並び `text` を、既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: 932 は [`encode_units`] と同じ
/// - 後: 932 は [`encode_units`] と同じ、1252 は表に無い文字も似た文字か `?` にする (WideCharToMultiByte の既定の変換と同じ、guest/oemnames.golden の name) @test(sake::guests oemnames::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
pub(super) fn answer_units(text: &[u16], code_page: CodePage) -> Result<Vec<u8>, PathError> {
    match code_page {
        CodePage::Western => Ok(text.iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => encode_units(text, code_page),
    }
}

/// 名前 `name` (WTF-8) を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: [`answer_units`] と同じ
/// - 後: 名前の UTF-16 の単位の並びを [`answer_units`] にしたバイト @test(western_names_follow_the_1252_table)
///
/// 篩型で絞らない: 名前はどの長さでも (コードページの表で引くだけ)
pub fn encode_name(name: &Wtf8, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    answer_units(&name.to_units(), code_page)
}

/// 単位 `units` と終わりの 0 の、ゲストへ書くバイト。
///
/// # 契約
/// - 後: 各単位の下位・上位のバイトの後に 0 が二つ @test(sake::guests fullpathw::the_default_host_matches_windows) @test(sake::guests wideenv::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[must_use]
pub fn terminated(units: &[u16]) -> Vec<u8> {
    units.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect()
}

/// 現在のディレクトリ `current` の名前の UTF-16 の単位。
///
/// # 契約
/// - 後: 根は `C:\`、他は `C:\` に部分を `\` で繋いだ単位 (終わりに区切りを付けない、guest/curdir.golden) @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 道筋はどの長さでも (繋ぐだけ)
#[must_use]
pub fn current_units(current: &HostPath) -> Vec<u16> {
    let mut text = ascii_units(b"C:\\");
    for (at, part) in current.parts().iter().enumerate() {
        if at > 0 {
            text.push(BACKSLASH);
        }
        text.extend(part.to_units());
    }
    text
}

/// 現在のディレクトリ `current` の名前 (`GetCurrentDirectoryA` の答え)。
///
/// # 契約
/// - 拒む: [`answer_units`] と同じ
/// - 後: [`current_units`] のバイト @test(sake::guests curdir::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn current_name(current: &HostPath, code_page: CodePage) -> Result<Vec<u8>, PathError> {
    answer_units(&current_units(current), code_page)
}

/// FindFirstFileA の名前を分けた結果: 探すディレクトリと、最後の部分の型紙。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// 探すディレクトリ。
    pub dir: HostPath,
    /// 最後の部分 (`*` と `?` を含みうる)。
    pub pattern: Wtf8,
}

/// FindFirstFileA の名前 `name` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 拒む: MAX_PATH を超える名前は扱わない。他は [`search_units`] と同じ
/// - 後: `page` で文字にして [`search_units`] で分けた結果 @test(search_names_split_like_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn search(name: &[u8], page: NamePage, current: &HostPath) -> Result<Search, PathError> {
    if name.len() > MAX_PATH_CHARS {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    search_units(&decode(name, page)?, current)
}

/// FindFirstFileW の名前 (UTF-16 の単位の並び) `text` を、探すディレクトリと型紙に分ける。
///
/// # 契約
/// - 拒む: 空の名前は PATH_NOT_FOUND、現在のディレクトリとつないで MAX_PATH を超える名前は PATH_NOT_FOUND、区切りで終わる名前と 255 単位を超える型紙は INVALID_PARAMETER (ゲストへ返す、guest/attrlong.golden と guest/findfile.golden と guest/findfilew.golden の empty_pattern・trailing)。ディレクトリの部分は `resolve` と同じ。247 単位を超える部分の後の区切り、型紙の `*`・`?` 以外の使えない文字、コロン、`.`・`..` の他の点か空白で終わる型紙、区切りの無い `C:` の名前は扱わない。`.`・`..` で終わる名前は [`search_dots`]
/// - 後: 最後の区切りまでを `resolve` で解釈したディレクトリ (区切りが無ければ現在のディレクトリ) と、その後ろの型紙 @test(search_names_split_like_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn search_units(text: &[u16], current: &HostPath) -> Result<Search, PathError> {
    if text.is_empty() {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    let rest = if text.get(1) == Some(&COLON) { text.get(2..).absent_default(Absent::PastEnd) } else { text };
    if !within_max_path(rest, current) {
        return Err(PathError::Guest(WinError::PATH_NOT_FOUND));
    }
    // 最後の部分が `.` か `..` の名前は、完全な名前にしてから、その親のディレクトリで最後の名前を探す。
    if let Some(search) = search_dots(text, current) {
        return search;
    }
    // 最後の区切りの後ろが型紙、前がディレクトリ (区切りが無ければ全てが型紙)。
    let mut split = text.rsplitn(2, |unit| separator(*unit));
    let pattern = split.next().absent_default(Absent::Empty);
    let dir = match split.next() {
        Some(head) => {
            let mut dir = head.to_vec();
            dir.push(BACKSLASH);
            resolve_units(&dir, current)?
        }
        None if text.get(1) == Some(&COLON) => return Err(PathError::Unsupported(Kernel32Case::DriveWithoutSeparator)),
        None => current.clone(),
    };
    if pattern.is_empty() && dir.parts().last().is_some_and(|part| part.to_units().len() > MEASURED_PART_UNITS) {
        return Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    }
    if pattern.is_empty() || pattern.len() > MAX_PART_UNITS {
        return Err(PathError::Guest(WinError::INVALID_PARAMETER));
    }
    if pattern.iter().any(|unit| *unit != STAR && *unit != QUESTION && forbidden(*unit)) || pattern.contains(&COLON) {
        return Err(PathError::Unsupported(Kernel32Case::UnusablePatternChar));
    }
    if matches!(pattern.last(), Some(&(DOT | SPACE))) {
        return Err(PathError::Unsupported(Kernel32Case::PatternEndsWithDotOrSpace));
    }
    Ok(Search { dir, pattern: Wtf8::from_units(pattern) })
}

/// 最後の部分が `.` か `..` の名前 `text` の分け方。他の名前と、ドライブの指定だけが付く名前は `None`。
///
/// # 契約
/// - 拒む: ディレクトリの部分は `resolve` と同じ。根を指す名前は FILE_NOT_FOUND (guest/findfilew.golden の dots.root)
/// - 後: 指すディレクトリの親と、その名前 (guest/findfilew.golden の dots.here・dots.up) @test(search_names_split_like_windows) @test(sake::guests findfilew::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(search_names_split_like_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ)
fn search_dots(text: &[u16], current: &HostPath) -> Option<Result<Search, PathError>> {
    let last = text.rsplit(|unit| separator(*unit)).next()?;
    if !matches!(last, [DOT] | [DOT, DOT]) {
        return None;
    }
    Some(resolve_units(text, current).and_then(|full| match full.parts().split_last() {
        Some((name, parents)) => Ok(Search { dir: HostPath::new(parents.to_vec()), pattern: name.clone() }),
        None => Err(PathError::Guest(WinError::FILE_NOT_FOUND)),
    }))
}

/// NTFS の名前の順の鍵 (大文字にした UTF-16 の並び)。
///
/// # 契約
/// - 後: 各々の UTF-16 の単位を測った大文字の表で写した並び @test(dos_wildcards_match_like_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
pub fn ntfs_order(name: &Wtf8) -> Vec<u16> {
    name.to_units().into_iter().map(sake::host::fold_unit).collect()
}
