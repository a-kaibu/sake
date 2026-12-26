//! 日付と時刻の関数の旗の意味 (guest/datefmt.golden)。

use super::render::{DateStyle, Omit};

/// LOCALE_USE_CP_ACP (地域のコードページの代わりに既定の ANSI コードページを使う)。
pub const USE_DEFAULT_CODE_PAGE: u32 = 0x4000_0000;
/// LOCALE_NOUSEROVERRIDE (利用者の上書きを使わない。sake に上書きは無い)。
const NO_USER_OVERRIDE: u32 = 0x8000_0000;
/// DATE_SHORTDATE・DATE_LONGDATE・DATE_USE_ALT_CALENDAR・DATE_YEARMONTH。
const SHORT_DATE: u32 = 1;
const LONG_DATE: u32 = 2;
const ALTERNATE_CALENDAR: u32 = 4;
const YEAR_MONTH: u32 = 8;
/// DATE_LTRREADING・DATE_RTLREADING・DATE_AUTOLAYOUT。
const LEFT_TO_RIGHT: u32 = 0x10;
const RIGHT_TO_LEFT: u32 = 0x20;
const AUTO_LAYOUT: u32 = 0x40;
/// TIME_NOMINUTESORSECONDS・TIME_NOSECONDS・TIME_NOTIMEMARKER・TIME_FORCE24HOURFORMAT。
const NO_MINUTES: u32 = 1;
const NO_SECONDS: u32 = 2;
const NO_MARKER: u32 = 4;
const TWENTY_FOUR_HOURS: u32 = 8;
/// 左から右の印 (U+200E) と右から左の印 (U+200F)。
const LEFT_MARK: u16 = 0x200E;
const RIGHT_MARK: u16 = 0x200F;

/// 旗のほかに、旗の意味を変えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// 書式を渡したか。
    pub given: bool,
    /// W 版か。
    pub wide: bool,
}

/// 日付の旗の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateFlags {
    /// 書式を渡さないときの書式。
    pub style: DateStyle,
    /// 地域の別の暦を使うか。
    pub eras: bool,
    /// 読む向きの印。
    pub mark: Option<u16>,
}

/// 日付の旗 `flags` を読む。`given` は書式を渡したか、`wide` は W 版か。
///
/// # 契約
/// - 拒む: 知らない旗、書式を選ぶ旗か向きの旗を二つ以上、書式と一緒の書式を選ぶ旗と NO_USER_OVERRIDE、A 版の左から・右からの旗なら `None`
/// - 後: 旗の意味 (書式を選ぶ旗が無ければ短い書式、自動の向きは左から) @kani(date_flag_rules) @test(sake::guests datefmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを分けるだけ)
#[must_use]
pub const fn date_flags(flags: u32, Call { given, wide }: Call) -> Option<DateFlags> {
    if given && flags & (SHORT_DATE | LONG_DATE | YEAR_MONTH | NO_USER_OVERRIDE) != 0 {
        return None;
    }
    let style = match flags & (SHORT_DATE | LONG_DATE | YEAR_MONTH) {
        0 | SHORT_DATE => DateStyle::Short,
        LONG_DATE => DateStyle::Long,
        YEAR_MONTH => DateStyle::YearMonth,
        _ => return None,
    };
    let mark = match flags & !(SHORT_DATE | LONG_DATE | YEAR_MONTH | ALTERNATE_CALENDAR | NO_USER_OVERRIDE | USE_DEFAULT_CODE_PAGE) {
        0 => None,
        LEFT_TO_RIGHT if wide => Some(LEFT_MARK),
        RIGHT_TO_LEFT if wide => Some(RIGHT_MARK),
        AUTO_LAYOUT => Some(LEFT_MARK),
        _ => return None,
    };
    Some(DateFlags { style, eras: flags & ALTERNATE_CALENDAR != 0, mark })
}

/// 時刻の旗 `flags` を、省く部分と 24 時間にするかに読む。`given` は書式を渡したか。
///
/// # 契約
/// - 拒む: 知らない旗か、書式と一緒の NO_USER_OVERRIDE なら `None`
/// - 後: 旗の意味 @kani(time_flag_rules) @test(sake::guests datefmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを分けるだけ)
#[must_use]
pub const fn time_flags(flags: u32, given: bool) -> Option<(Omit, bool)> {
    let own = NO_MINUTES | NO_SECONDS | NO_MARKER | TWENTY_FOUR_HOURS;
    if flags & !(own | NO_USER_OVERRIDE | USE_DEFAULT_CODE_PAGE) != 0 || (given && flags & NO_USER_OVERRIDE != 0) {
        return None;
    }
    let omit = Omit { minutes: flags & NO_MINUTES != 0, seconds: flags & NO_SECONDS != 0, marker: flags & NO_MARKER != 0 };
    Some((omit, flags & TWENTY_FOUR_HOURS != 0))
}

#[cfg(kani)]
mod proofs;
