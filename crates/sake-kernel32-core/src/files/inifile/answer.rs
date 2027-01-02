//! 初期化ファイルへの問い合わせと、中身のバイトからの答え。

use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;

use super::{Change, Fitted, Refusal, Section, find_section, fit_list, fit_text, parse, parse_int, rewrite};
use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, encode_into, wide};

/// 読む問い合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Ask {
    /// GetPrivateProfileString。
    Text {
        /// 節の名前 (NULL なら節の名前の一覧)。
        section: Option<Vec<u16>>,
        /// 鍵 (NULL なら節の鍵の一覧)。
        key: Option<Vec<u16>>,
        /// 既定の値 (後ろの空白を除いたもの)。
        default: Vec<u16>,
        /// 入れ物の大きさ (1 以上)。
        size: u32,
        /// 入れ物の文字の形 (A 版か W 版)。
        chars: Encoding,
    },
    /// GetPrivateProfileInt。
    Number {
        /// 節の名前。
        section: Vec<u16>,
        /// 鍵。
        key: Vec<u16>,
        /// 既定の値。
        default: u32,
    },
}

/// 書く変更 (WritePrivateProfileString)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Edit {
    /// 節の名前。
    pub section: Vec<u16>,
    /// 鍵 (NULL なら節を消す)。
    pub key: Option<Vec<u16>>,
    /// 値 (NULL なら鍵を消す)。
    pub value: Option<Vec<u16>>,
}

/// 決まった答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// 戻り値。
    pub value: u32,
    /// 最後のエラー。
    pub error: WinError,
    /// 入れ物の先頭から書くバイト (数の問い合わせは空)。
    pub bytes: Vec<u8>,
}

/// 測っていない形の、扱わない場合の名前。
#[must_use]
pub const fn case_of(refusal: Refusal) -> Kernel32Case {
    match refusal {
        Refusal::NulInFile => Kernel32Case::ProfileNulInFile,
        Refusal::BareLineFeed => Kernel32Case::ProfileBareLineFeed,
        Refusal::BareCarriageReturn => Kernel32Case::ProfileBareCarriageReturn,
        Refusal::IndentedComment => Kernel32Case::ProfileIndentedComment,
        Refusal::SectionUnclosed => Kernel32Case::ProfileSectionUnclosed,
        Refusal::SectionNameUnmeasured => Kernel32Case::ProfileSectionNameUnmeasured,
        Refusal::IndentedSection => Kernel32Case::ProfileIndentedSection,
        Refusal::EmptyKey => Kernel32Case::ProfileEmptyKey,
        Refusal::NonAsciiCase => Kernel32Case::ProfileNonAsciiCase,
        Refusal::ZeroSize => Kernel32Case::ProfileZeroSize,
        Refusal::TruncatedNonAscii => Kernel32Case::ProfileTruncatedNonAscii,
        Refusal::EmptyList => Kernel32Case::ProfileEmptyList,
        Refusal::ListBufferUnder2 => Kernel32Case::ProfileListBufferUnder2,
        Refusal::SignedHex => Kernel32Case::ProfileSignedHex,
        Refusal::IntBaseUnmeasured => Kernel32Case::ProfileIntBaseUnmeasured,
        Refusal::IntOverflow => Kernel32Case::ProfileIntOverflow,
        Refusal::HexWithoutDigits => Kernel32Case::ProfileHexWithoutDigits,
        Refusal::SignWithoutDigits => Kernel32Case::ProfileSignWithoutDigits,
    }
}

/// UTF-16LE の印。
const UTF16_MARK: [u8; 2] = [0xFF, 0xFE];

/// ファイルの中身の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Contents {
    /// 既定の ANSI コードページ。
    Ansi,
    /// 印の付いた UTF-16LE。
    Utf16,
}

/// コードページの最も近い文字 (無ければ `?`) のバイト (WideCharToMultiByte の旗の無い変換)。
fn narrowed(units: &[u16], code_page: CodePage) -> Vec<u8> {
    encode_into(units, code_page, true, b'?', None).bytes.to_vec()
}

/// ファイルの中身のバイトを文字の形と UTF-16 にする。
fn decoded(data: &[u8], code_page: CodePage) -> Result<(Contents, Vec<u16>), Kernel32Case> {
    if data.starts_with(&[0xFE, 0xFF]) {
        return Err(Kernel32Case::ProfileUnicodeFile);
    }
    let Some(body) = data.strip_prefix(&UTF16_MARK) else {
        return Ok((Contents::Ansi, wide(data, code_page).ok_or(Kernel32Case::ProfileFileUnreadable)?));
    };
    let (pairs, odd) = body.as_chunks::<2>();
    if !odd.is_empty() {
        return Err(Kernel32Case::ProfileFileUnreadable);
    }
    Ok((Contents::Utf16, pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()))
}

/// 引数の文字列を、ファイルの文字の形で表せる文字にする。
fn stored(units: &[u16], contents: Contents, code_page: CodePage) -> Result<Vec<u16>, Kernel32Case> {
    match contents {
        Contents::Ansi => wide(&narrowed(units, code_page), code_page).ok_or(Kernel32Case::ProfileFileUnreadable),
        Contents::Utf16 => Ok(units.to_vec()),
    }
}

fn le_bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// 入れ物へ書く答え。余裕があれば最後のエラーは `fits`、切ったなら `short`。
const fn told(value: u32, whole: bool, bytes: Vec<u8>, fits: WinError, short: WinError) -> Reply {
    Reply { value, error: if whole { fits } else { short }, bytes }
}

const fn number(value: u32, error: WinError) -> Reply {
    Reply { value, error, bytes: Vec::new() }
}

/// 932 では二バイトの文字の途中を切る規則を測っていないので、ASCII でないバイトを切る答えは断る。
fn cut_unmeasured<'a>(mut texts: impl Iterator<Item = &'a Vec<u8>>, cut: bool, code_page: CodePage) -> Result<(), Kernel32Case> {
    if cut && code_page == CodePage::Japanese && !texts.all(|text| text.is_ascii()) {
        return Err(case_of(Refusal::TruncatedNonAscii));
    }
    Ok(())
}

/// 一つの文字列の答え。
fn text_reply(text: &[u16], (size, chars): (u32, Encoding), code_page: CodePage, fits: WinError, short: WinError) -> Result<Reply, Kernel32Case> {
    match chars {
        Encoding::Wide => {
            let Fitted { units, len, whole } = fit_text(text, size).map_err(case_of)?;
            Ok(told(len, whole, le_bytes(&units), fits, short))
        }
        Encoding::Ansi => {
            let text = narrowed(text, code_page);
            let Fitted { units, len, whole } = fit_text(&text, size).map_err(case_of)?;
            cut_unmeasured(core::iter::once(&text), sake_num::host_len(len) < text.len(), code_page)?;
            Ok(told(len, whole, units, fits, short))
        }
    }
}

/// 名前の一覧の答え。
fn list_reply(names: &[&[u16]], (size, chars): (u32, Encoding), code_page: CodePage) -> Result<Reply, Kernel32Case> {
    let (fits, short) = (WinError::SUCCESS, WinError::MORE_DATA);
    match chars {
        Encoding::Wide => {
            let names: Vec<Vec<u16>> = names.iter().map(|name| name.to_vec()).collect();
            let Fitted { units, len, whole } = fit_list(&names, size).map_err(case_of)?;
            Ok(told(len, whole, le_bytes(&units), fits, short))
        }
        Encoding::Ansi => {
            let names: Vec<Vec<u8>> = names.iter().map(|name| narrowed(name, code_page)).collect();
            let Fitted { units, len, whole } = fit_list(&names, size).map_err(case_of)?;
            cut_unmeasured(names.iter(), !whole, code_page)?;
            Ok(told(len, whole, units, fits, short))
        }
    }
}

/// ファイルの中身 `data` (無ければ `None`) で問い合わせ `ask` に答える。
///
/// # Errors
/// UTF-16BE の印で始まる中身、コードページで読めない中身、測っていない形。
pub fn answer(data: Option<&[u8]>, ask: &Ask, code_page: CodePage) -> Result<Reply, Kernel32Case> {
    let (contents, sections) = match data {
        Some(data) => {
            let (contents, text) = decoded(data, code_page)?;
            (contents, Some(parse(&text).map_err(case_of)?))
        }
        None => (Contents::Ansi, None),
    };
    let found = |section: &[u16]| -> Result<Option<&Section>, Kernel32Case> {
        match &sections {
            Some(all) => find_section(all, &stored(section, contents, code_page)?).map_err(case_of),
            None => Ok(None),
        }
    };
    match ask {
        Ask::Text { section: None, key: _, default, size, chars } => {
            // 無いファイルの節の一覧は、既定の値を答える。
            let Some(all) = &sections else { return text_reply(default, (*size, *chars), code_page, WinError::FILE_NOT_FOUND, WinError::FILE_NOT_FOUND) };
            let names: Vec<&[u16]> = all.iter().map(|section| section.name.as_slice()).collect();
            list_reply(&names, (*size, *chars), code_page)
        }
        Ask::Text { section: Some(section), key, default, size, chars } => {
            let pair = match (found(section)?, key) {
                (Some(section), None) => {
                    let keys: Vec<&[u16]> = section.pairs.iter().map(|pair| pair.key.as_slice()).collect();
                    if keys.is_empty() {
                        return Err(case_of(Refusal::EmptyList));
                    }
                    return list_reply(&keys, (*size, *chars), code_page);
                }
                (Some(section), Some(key)) => section.pair(&stored(key, contents, code_page)?).map_err(case_of)?,
                (None, _) => None,
            };
            let (text, fits, short) = match pair {
                Some(pair) => (&pair.value, WinError::SUCCESS, WinError::MORE_DATA),
                None => (default, WinError::FILE_NOT_FOUND, WinError::FILE_NOT_FOUND),
            };
            text_reply(text, (*size, *chars), code_page, fits, short)
        }
        Ask::Number { section, key, default } => {
            let pair = match found(section)? {
                Some(section) => section.pair(&stored(key, contents, code_page)?).map_err(case_of)?,
                None => None,
            };
            Ok(match pair {
                None => number(*default, WinError::FILE_NOT_FOUND),
                Some(pair) if pair.quoted && pair.value.is_empty() => return Err(Kernel32Case::ProfileQuotedNumber),
                Some(pair) if pair.value.is_empty() => number(*default, WinError::SUCCESS),
                Some(pair) => number(parse_int(&pair.value).map_err(case_of)?, WinError::SUCCESS),
            })
        }
    }
}

/// 書いても同じ名前と値として読み直せない文字があるか。
fn unreadable_back(section: &[u16], key: Option<&[u16]>, value: Option<&[u16]>) -> bool {
    section.contains(&0x5D)
        || key.is_some_and(|key| key.contains(&0x3D) || matches!(key.first(), Some(0x3B | 0x5B)))
        || [Some(section), key, value].into_iter().flatten().any(|text| text.iter().any(|unit| matches!(*unit, 0x0A | 0x0D)))
}

/// 読んだ中身 `data` に変更 `edit` をしたバイト。
///
/// # Errors
/// UTF-16BE の印で始まる中身、コードページで往復しない中身、読み直せなくなる名前や値、測っていない形。
pub fn edited(data: &[u8], edit: &Edit, code_page: CodePage) -> Result<Vec<u8>, Kernel32Case> {
    let (contents, text) = decoded(data, code_page)?;
    if contents == Contents::Ansi && narrowed(&text, code_page) != data {
        return Err(Kernel32Case::ProfileFileUnreadable);
    }
    let section = stored(&edit.section, contents, code_page)?;
    let key = edit.key.as_ref().map(|key| stored(key, contents, code_page)).transpose()?;
    let value = edit.value.as_ref().map(|value| stored(value, contents, code_page)).transpose()?;
    if unreadable_back(&section, key.as_deref(), value.as_deref()) {
        return Err(Kernel32Case::ProfileUnwritableText);
    }
    let written = rewrite(&text, Change { section: &section, key: key.as_deref(), value: value.as_deref() }).map_err(case_of)?;
    match contents {
        Contents::Ansi => Ok(narrowed(&written, code_page)),
        Contents::Utf16 => {
            // 印だけのファイルは、書き足す前に空の行を置く。消すだけの結果は測っていない。
            let lead: &[u16] = match (text.is_empty(), written.is_empty()) {
                (true, true) => return Err(Kernel32Case::ProfileUnicodeFile),
                (true, false) => &[0x0D, 0x0A],
                (false, _) => &[],
            };
            Ok([UTF16_MARK.to_vec(), le_bytes(lead), le_bytes(&written)].concat())
        }
    }
}
