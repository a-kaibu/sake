//! 暦の表 (guest/calinfo.golden の Windows 実機の値) を引く。

mod table;

use sake_num::{Absent, OrAbsent as _};

pub use self::table::TEXTS;

/// 表の地域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// 英語 (米国、0x0409)。
    English,
    /// 日本語 (日本、0x0411)。
    Japanese,
}

/// 一つの地域と暦の、種類 1..=0x37 の文字列。
pub struct CalendarTexts {
    /// 地域。
    pub region: Region,
    /// 暦の番号。
    pub calendar: u32,
    /// 種類 - 1 の位置の、呼び戻しへ順に渡す文字列。
    pub texts: [&'static [&'static str]; KINDS],
}

/// 地域 `region` の暦 `calendar` の、種類 `kind` の文字列の並び。
///
/// # 契約
/// - 後: 表の並び。無い暦か種類なら空 @test(sake::guests datefmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn texts(region: Region, calendar: u32, kind: usize) -> &'static [&'static str] {
    let row = table::TEXTS.iter().find(|row| row.region == region && row.calendar == calendar);
    row.and_then(|row| row.texts.get(kind.wrapping_sub(1)).copied()).absent_default(Absent::PastEnd)
}

/// 種類の数 (1 から CAL_SABBREVDAYNAME7 0x37)。
pub const KINDS: usize = 0x37;
