//! `GetDateFormatEx`・`GetTimeFormatEx`: 地域を名前で渡す W 版 (guest/locex.golden)。

use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DateTexts, MAX_TEXT, What, format, refused};
use crate::cases::Kernel32Case;
use crate::locale::by_name::{ByName, by_name};

/// 名前の指す地域の番号。NULL は利用者の既定の地域。
fn number(state: &mut dyn DateTexts, name: Va) -> Result<LocaleNumber, Halt> {
    if name.get() == 0 {
        return Ok(LocaleNumber(0));
    }
    let units = state.guest().wide_string(name, MAX_TEXT)?.ok_or(refused(Kernel32Case::TextTooLong))?;
    match by_name(&units) {
        ByName::Default => Ok(LocaleNumber(0)),
        ByName::Invariant | ByName::Unknown => Ok(LocaleNumber(0x7F)),
        ByName::Listed(Some(id @ (0x409 | 0x411))) => Ok(LocaleNumber(id)),
        ByName::Listed(_) | ByName::Bad => Err(refused(Kernel32Case::DateLocaleUnmeasured)),
    }
}

/// `GetDateFormatEx(名前, 旗, 日付, 書式, 入れ物, 大きさ, 暦)`。
///
/// # Errors
/// 表の他の地域と暦の指定は扱わない使い方。
///
/// # 契約
/// - 後: 空の名前の暦は 0 と `ERROR_INVALID_PARAMETER`、他は同じ地域の `GetDateFormatW` の答え @test(sake::guests locex::the_default_host_matches_windows)
pub fn get_date_format_ex(state: &mut dyn DateTexts, (name, flags, when, pattern, text, size, calendar): (Va, Flags, Va, Va, Va, DataLength, Va)) -> Result<Answer, Halt> {
    if calendar.get() != 0 {
        if u16::from_le_bytes(state.guest().read(calendar)?) == 0 {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
        }
        return Err(refused(Kernel32Case::DateLocaleUnmeasured));
    }
    let locale = number(state, name)?;
    format(state, What::Date, Encoding::Wide, (locale, flags, when, pattern, text, size))
}

/// `GetTimeFormatEx(名前, 旗, 時刻, 書式, 入れ物, 大きさ)`。
///
/// # Errors
/// [`get_date_format_ex`] と同じ。
pub fn get_time_format_ex(state: &mut dyn DateTexts, (name, flags, when, pattern, text, size): (Va, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    let locale = number(state, name)?;
    format(state, What::Time, Encoding::Wide, (locale, flags, when, pattern, text, size))
}
