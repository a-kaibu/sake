//! 初期化ファイルへの問い合わせと、中身のバイトからの答え。

use sake_save::Save;
use sake_winapi::error::WinError;

use super::{Change, Fitted, Refusal, Section, find_section, fit_list, fit_text, parse, parse_int, rewrite};
use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, ansi, wide};

/// 読む問い合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Ask {
    /// GetPrivateProfileStringA。
    Text {
        /// 節の名前 (NULL なら節の名前の一覧)。
        section: Option<Vec<u16>>,
        /// 鍵 (NULL なら節の鍵の一覧)。
        key: Option<Vec<u16>>,
        /// 既定の値 (後ろの空白を除いたもの)。
        default: Vec<u16>,
        /// 入れ物の大きさ (1 以上)。
        size: u32,
    },
    /// GetPrivateProfileIntA。
    Number {
        /// 節の名前。
        section: Vec<u16>,
        /// 鍵。
        key: Vec<u16>,
        /// 既定の値。
        default: u32,
    },
}

/// 書く変更 (WritePrivateProfileStringA)。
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
    /// 入れ物の先頭から書くバイト (GetPrivateProfileIntA は空)。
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
        Refusal::LineBeforeSection => Kernel32Case::ProfileLineBeforeSection,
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

/// Unicode の印 (UTF-16 か UTF-8 の BOM) で始まる中身か。
fn marked(data: &[u8]) -> bool {
    data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) || data.starts_with(&[0xEF, 0xBB, 0xBF])
}

/// ファイルの中身のバイトを節に分ける。
fn sections_of(data: &[u8], code_page: CodePage) -> Result<Vec<Section>, Kernel32Case> {
    if marked(data) {
        return Err(Kernel32Case::ProfileUnicodeFile);
    }
    parse(&wide(data, code_page).ok_or(Kernel32Case::ProfileFileUnreadable)?).map_err(case_of)
}

fn bytes_of(units: &[u16], code_page: CodePage) -> Result<Vec<u8>, Kernel32Case> {
    ansi(units, code_page).ok_or(Kernel32Case::CharNotIn1252)
}

/// 入れ物へ書く答え。切らずに入れば最後のエラーは `fits`、切れば `short`。
fn told(fitted: Fitted, fits: WinError, short: WinError) -> Reply {
    let error = if fitted.whole { fits } else { short };
    Reply { value: fitted.len, error, bytes: fitted.bytes }
}

const fn number(value: u32, error: WinError) -> Reply {
    Reply { value, error, bytes: Vec::new() }
}

/// ファイルの中身 `data` (無ければ `None`) で問い合わせ `ask` に答える。
///
/// # Errors
/// Unicode の印で始まる中身、コードページで読めないか書けない文字、測っていない形。
pub fn answer(data: Option<&[u8]>, ask: &Ask, code_page: CodePage) -> Result<Reply, Kernel32Case> {
    let sections = match data {
        Some(data) => Some(sections_of(data, code_page)?),
        None => None,
    };
    let found = |section: &[u16]| -> Result<Option<&Section>, Kernel32Case> {
        match &sections {
            Some(all) => find_section(all, section).map_err(case_of),
            None => Ok(None),
        }
    };
    let list = |names: Vec<&[u16]>, size: u32| -> Result<Reply, Kernel32Case> {
        let names = names.into_iter().map(|name| bytes_of(name, code_page)).collect::<Result<Vec<_>, _>>()?;
        Ok(told(fit_list(&names, size).map_err(case_of)?, WinError::SUCCESS, WinError::MORE_DATA))
    };
    match ask {
        Ask::Text { section: None, key: _, default: _, size } => {
            let Some(all) = &sections else { return Err(Kernel32Case::ProfileSectionsOfMissingFile) };
            list(all.iter().map(|section| section.name.as_slice()).collect(), *size)
        }
        Ask::Text { section: Some(section), key, default, size } => {
            let pair = match (found(section)?, key) {
                (Some(section), None) => return list(section.pairs.iter().map(|pair| pair.key.as_slice()).collect(), *size),
                (Some(section), Some(key)) => section.pair(key).map_err(case_of)?,
                (None, _) => None,
            };
            let (text, fits, short) = match pair {
                Some(pair) => (&pair.value, WinError::SUCCESS, WinError::MORE_DATA),
                None => (default, WinError::FILE_NOT_FOUND, WinError::FILE_NOT_FOUND),
            };
            Ok(told(fit_text(&bytes_of(text, code_page)?, *size).map_err(case_of)?, fits, short))
        }
        Ask::Number { section, key, default } => {
            let pair = match found(section)? {
                Some(section) => section.pair(key).map_err(case_of)?,
                None => None,
            };
            Ok(match pair {
                None => number(*default, WinError::FILE_NOT_FOUND),
                Some(pair) if pair.quoted => return Err(Kernel32Case::ProfileQuotedNumber),
                Some(pair) if pair.value.is_empty() => number(*default, WinError::SUCCESS),
                Some(pair) => number(parse_int(&pair.value).map_err(case_of)?, WinError::SUCCESS),
            })
        }
    }
}

/// 読んだ中身 `data` に変更 `edit` をしたバイト。
///
/// # Errors
/// Unicode の印で始まる中身、コードページで往復しない中身、書けない文字、測っていない形。
pub fn edited(data: &[u8], edit: &Edit, code_page: CodePage) -> Result<Vec<u8>, Kernel32Case> {
    if marked(data) {
        return Err(Kernel32Case::ProfileUnicodeFile);
    }
    let text = wide(data, code_page).ok_or(Kernel32Case::ProfileFileUnreadable)?;
    if ansi(&text, code_page).as_deref() != Some(data) {
        return Err(Kernel32Case::ProfileFileUnreadable);
    }
    let Edit { section, key, value } = edit;
    let text = rewrite(&text, Change { section, key: key.as_deref(), value: value.as_deref() }).map_err(case_of)?;
    bytes_of(&text, code_page)
}
