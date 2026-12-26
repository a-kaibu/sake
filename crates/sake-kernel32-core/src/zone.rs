//! 時差の決まり (TIME_ZONE_INFORMATION) の読み方と、世界時と地方時の間の変換。Windows 実機 (guest/zones.golden) で測った規則は
//! sake の kernel32 の zone にある。

use sake_num::{Absent, OrAbsent as _};
use sake_variant::calendar::{DAY_SECONDS, Month, month_length};

use crate::clock::{LARGEST, SECOND, calendar};
use crate::files::dostime::{days_before, from_fields};

/// TIME_ZONE_INFORMATION の大きさ。
pub const ZONE_INFO_LEN: usize = 172;
/// DYNAMIC_TIME_ZONE_INFORMATION の鍵の名前の大きさ (UTF-16 の単位の数) と、全体の大きさ (終わりに旗)。
pub const KEY_UNITS: usize = 128;
/// DYNAMIC_TIME_ZONE_INFORMATION の大きさ (終わりに旗)。
pub const DYNAMIC_LEN: usize = ZONE_INFO_LEN + 2 * KEY_UNITS + 4;

/// 夏時間の無い時差 (UTC から地方時を引いた分) と、その地域のレジストリの鍵の名前 (guest/zones.golden の `keyed`)。
pub const FIXED_ZONES: [(i32, &str); 25] = [
    (-780, "UTC+13"),
    (-720, "UTC+12"),
    (-660, "Central Pacific Standard Time"),
    (-600, "E. Australia Standard Time"),
    (-570, "AUS Central Standard Time"),
    (-540, "Tokyo Standard Time"),
    (-480, "Singapore Standard Time"),
    (-420, "SE Asia Standard Time"),
    (-390, "Myanmar Standard Time"),
    (-345, "Nepal Standard Time"),
    (-330, "India Standard Time"),
    (-300, "West Asia Standard Time"),
    (-270, "Afghanistan Standard Time"),
    (-240, "Arabian Standard Time"),
    (-180, "Arab Standard Time"),
    (-120, "South Africa Standard Time"),
    (-60, "W. Central Africa Standard Time"),
    (0, "UTC"),
    (60, "Cape Verde Standard Time"),
    (120, "UTC-02"),
    (180, "SA Eastern Standard Time"),
    (240, "SA Western Standard Time"),
    (300, "SA Pacific Standard Time"),
    (420, "US Mountain Standard Time"),
    (600, "Hawaiian Standard Time"),
];

/// 切り替えの SYSTEMTIME の欄。
pub type Cut = [u64; 8];

/// 時差の決まり (TIME_ZONE_INFORMATION の名前を除いた欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    /// 時差 (UTC から地方時を引いた分)。
    bias: i32,
    /// 標準の時刻へ切り替える時刻 (夏時間の地方時) と、標準のずれ。
    standard: (Cut, i32),
    /// 夏の時刻へ切り替える時刻 (標準の地方時) と、夏のずれ。
    daylight: (Cut, i32),
}

/// 変換の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 世界時から地方時。
    ToLocal,
    /// 地方時から世界時。
    ToUtc,
}

impl Zone {
    /// TIME_ZONE_INFORMATION の 172 バイトの決まり。
    ///
    /// # 契約
    /// - 後: Bias・StandardDate・StandardBias・DaylightDate・DaylightBias の値 @kani(zone_fields_are_read_in_place)
    ///
    /// 篩型で絞らない: どのバイトの並びでも (読むだけ)
    #[must_use]
    pub fn of(bytes: &[u8; ZONE_INFO_LEN]) -> Zone {
        let (words, _) = bytes.as_chunks::<4>();
        let word = |at: usize| i32::from_le_bytes(words.get(at).copied().absent_default(Absent::PastEnd));
        Zone { bias: word(0), standard: (cut_at(words, 17), word(21)), daylight: (cut_at(words, 38), word(42)) }
    }

    /// 時刻 `ticks` (`fields` の FILETIME) に使う時差 (分)。
    ///
    /// # 契約
    /// - 拒む: 切り替えの時刻が表せなければ `None`
    /// - 後: 夏時間が無ければ Bias、有ればその時刻の期間のずれも足した値 (32 ビットで回る) @test(sake::guests zones::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[must_use]
    pub fn bias_at(self, way: Way, fields: &Cut, ticks: u64) -> Option<i32> {
        let ((standard, standard_bias), (daylight, daylight_bias)) = (self.standard, self.daylight);
        let ([_, standard_month, ..], [_, daylight_month, ..], [own_year, ..]) = (standard, daylight, *fields);
        if standard_month == 0 || daylight_month == 0 {
            return Some(self.bias);
        }
        let (summer_bias, winter_bias) = (self.bias.wrapping_add(daylight_bias), self.bias.wrapping_add(standard_bias));
        let year = match way {
            Way::ToLocal => shifted(ticks, self.bias, Way::ToLocal).map(year_of).absent(Absent::OutOfRange, own_year),
            Way::ToUtc => own_year,
        };
        let edge = |cut: &Cut, before: i32| {
            let local = cut_ticks(cut, year)?.cast_signed();
            Some(match way {
                Way::ToLocal => local.saturating_add(ticks_of(before)),
                Way::ToUtc => local,
            })
        };
        let summer = in_summer(Summer { standard: edge(&standard, summer_bias)?, daylight: edge(&daylight, winter_bias)? }, ticks.cast_signed());
        Some(if summer { summer_bias } else { winter_bias })
    }
}

/// 4 バイトの並び `words` の、`first` 番目からの SYSTEMTIME の欄。
///
/// # 契約
/// - 後: 16 ビットの 8 つの欄 (並びの外は 0) @kani(zone_fields_are_read_in_place)
///
/// 篩型で絞らない: 位置はどの値でも (無ければ 0)
#[must_use]
pub fn cut_at(words: &[[u8; 4]], first: usize) -> Cut {
    let mut fields = [0_u64; 8];
    for (pair, word) in fields.as_chunks_mut::<2>().0.iter_mut().zip(words.get(first..).absent_default(Absent::PastEnd)) {
        let [a, b, c, d] = *word;
        *pair = [u64::from(u16::from_le_bytes([a, b])), u64::from(u16::from_le_bytes([c, d]))];
    }
    fields
}

/// 時刻 `at` が夏時間か。`standard` と `daylight` は標準と夏の時刻へ切り替える時刻。
///
/// # 契約
/// - 後: 夏が標準より前なら夏から標準の前まで、他は標準から夏の前まで (南半球) を除いた時刻が真 @kani(summer_lies_between_the_cuts)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[must_use]
pub const fn in_summer(Summer { standard, daylight }: Summer, at: i64) -> bool {
    if daylight < standard { daylight <= at && at < standard } else { at < standard || daylight <= at }
}

/// 分の時差 `bias` の 100 ナノ秒の数。
///
/// # 契約
/// - 後: 秒の数を 32 ビットで回してから 100 ナノ秒にした値 @kani(shifts_undo_each_other)
///
/// 篩型で絞らない: 時差はどの値でも (掛けるだけ)
#[must_use]
pub fn ticks_of(bias: i32) -> i64 {
    i64::from(bias.wrapping_mul(60)).saturating_mul(SECOND.cast_signed())
}

/// 時刻 `ticks` を時差 `bias` で `way` の向きに動かした時刻。
///
/// # 契約
/// - 拒む: 0 より前か [`LARGEST`] より後なら `None`
/// - 後: 地方時へは時差を引き、世界時へは足した時刻 @kani(shifts_undo_each_other)
///
/// 篩型で絞らない: 時刻と時差はどの値でも (範囲の外は None)
#[must_use]
pub fn shifted(ticks: u64, bias: i32, way: Way) -> Option<u64> {
    let moved = match way {
        Way::ToLocal => ticks.checked_add_signed(ticks_of(bias).checked_neg()?),
        Way::ToUtc => ticks.checked_add_signed(ticks_of(bias)),
    };
    moved.filter(|ticks| *ticks <= LARGEST)
}

/// FILETIME の年。
///
/// # 契約
/// - 後: 暦の年 @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (分解するだけ)
#[must_use]
pub fn year_of(ticks: u64) -> u64 {
    let [low, high, ..] = calendar(ticks);
    u64::from(u16::from_le_bytes([low, high]))
}

/// 切り替え `cut` の、年 `year` での地方時。
///
/// # 契約
/// - 拒む: 月・第何・時刻が範囲の外なら `None`
/// - 後: 年の欄が 0 なら [`cut_day`] の日、0 でなければその日付の FILETIME @test(cuts_fall_on_the_named_weekday) @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年はどの値でも (誤りは None)
#[must_use]
pub fn cut_ticks(cut: &Cut, year: u64) -> Option<u64> {
    let [fixed_year, month, weekday, day, hour, minute, second, milliseconds] = *cut;
    if fixed_year != 0 {
        return from_fields(cut);
    }
    let before = days_before(Month { year, month });
    let day = cut_day(CutDay { weekday, week: day, first: before.saturating_add(1) % 7, length: month_length(Month { year, month }) })?;
    // 年は SYSTEMTIME の範囲を超えることがある (30827 年の終わりの地方時) ので、日の中の時刻だけを確かめる。
    let of_day = from_fields(&[1601, 1, 0, 1, hour, minute, second, milliseconds])?;
    Some(before.saturating_add(day.saturating_sub(1)).saturating_mul(DAY_SECONDS).saturating_mul(SECOND).saturating_add(of_day))
}

/// 始めの日の曜日が `first` で `length` 日ある月の、第 `week` の曜日 `weekday` (日曜が 0、7 も日曜) の日。
///
/// # 契約
/// - 拒む: `week` が 1 から 5 の外か、月が無ければ (長さ 0) `None`
/// - 後: その曜日の `week` 番目の日。月に無ければ最後のその曜日 @kani(cut_days_are_the_named_weekday)
///
/// 篩型で絞らない: 欄はゲストの値で、u64 の全ての値をとる (誤りは None)
#[must_use]
pub const fn cut_day(CutDay { weekday, week, first, length }: CutDay) -> Option<u64> {
    if week == 0 || week > 5 || length < 28 {
        return None;
    }
    let day = (weekday % 7).saturating_add(7).saturating_sub(first) % 7;
    let day = day.saturating_add(1).saturating_add(week.saturating_sub(1).saturating_mul(7));
    Some(if day > length { day.saturating_sub(7) } else { day })
}

/// Bias だけの TIME_ZONE_INFORMATION。
///
/// # 契約
/// - 後: 始めの 4 バイトが `bias`、他は 0 @kani(zone_fields_are_read_in_place)
///
/// 篩型で絞らない: 時差はどの値でも (書くだけ)
#[must_use]
pub fn plain_info(bias: i32) -> [u8; ZONE_INFO_LEN] {
    let mut info = [0_u8; ZONE_INFO_LEN];
    for (slot, byte) in info.iter_mut().zip(bias.to_le_bytes()) {
        *slot = byte;
    }
    info
}

/// 鍵の名前 `key` (大文字と小文字を区別しない) の地域の時差。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無ければ `None`
/// - 後: 表の時差と、表の綴りの名前 @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub fn named_bias(key: &[u16]) -> Option<(i32, &'static str)> {
    for (bias, known) in FIXED_ZONES {
        if key.len() == known.len() && key.iter().zip(known.bytes()).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))) {
            return Some((bias, known));
        }
    }
    None
}

/// 夏の時刻と標準の時刻へ切り替える時刻。
#[derive(Clone, Copy, Debug)]
pub struct Summer {
    /// 標準の時刻へ切り替える時刻。
    pub standard: i64,
    /// 夏の時刻へ切り替える時刻。
    pub daylight: i64,
}

/// 切り替えの日を決める値。
#[derive(Clone, Copy, Debug)]
pub struct CutDay {
    /// 曜日 (日曜が 0)。
    pub weekday: u64,
    /// 月の第何 (5 は最後)。
    pub week: u64,
    /// 月の始めの日の曜日。
    pub first: u64,
    /// 月の日の数。
    pub length: u64,
}

impl Zone {
    /// 時差 `bias` (分) だけの、夏時間の無い決まり。
    ///
    /// # 契約
    /// - 後: 切り替えと標準・夏のずれは 0 @test(sake::guests zones::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時差はどの値でも (置くだけ)
    #[must_use]
    pub const fn fixed(bias: i32) -> Self {
        Self { bias, standard: ([0; 8], 0), daylight: ([0; 8], 0) }
    }

    /// `fields` (SYSTEMTIME の欄) の時刻を `way` の向きに変えた FILETIME。
    ///
    /// # 契約
    /// - 拒む: 時刻か切り替えか答えが表せなければ `None`
    /// - 後: [`Zone::bias_at`] の時差で動かした時刻 @test(sake::guests zones::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (誤りは None)
    #[must_use]
    pub fn converted(self, way: Way, fields: &Cut) -> Option<u64> {
        let ticks = from_fields(fields)?;
        shifted(ticks, self.bias_at(way, fields, ticks)?, way)
    }
}

/// GetDynamicTimeZoneInformation が書く、時差 `bias` のホストの決まり。
///
/// # 契約
/// - 後: [`plain_info`] と、[`FIXED_ZONES`] の鍵の名前 (表に無ければ空) と、夏時間を使わない旗 (名前が空のときだけ 1) @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時差はどの値でも (表を引くだけ)
#[must_use]
pub fn dynamic_info(bias: i32) -> Vec<u8> {
    let mut key = "";
    for (zone, name) in FIXED_ZONES {
        if zone == bias {
            key = name;
        }
    }
    let mut info = plain_info(bias).to_vec();
    info.extend(key.encode_utf16().flat_map(u16::to_le_bytes));
    info.resize(DYNAMIC_LEN.saturating_sub(4), 0);
    info.extend(u32::from(key.is_empty()).to_le_bytes());
    info
}

/// DYNAMIC_TIME_ZONE_INFORMATION の鍵の名前。
///
/// # 契約
/// - 後: 鍵の名前の欄の、0 の単位の前まで @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: どのバイトの並びでも (読むだけ)
#[must_use]
pub fn key_name(bytes: &[u8; DYNAMIC_LEN]) -> Vec<u16> {
    let units = bytes.get(ZONE_INFO_LEN..).absent_default(Absent::PastEnd).as_chunks::<2>().0;
    units.iter().map(|pair| u16::from_le_bytes(*pair)).take(KEY_UNITS).take_while(|unit| *unit != 0).collect()
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
