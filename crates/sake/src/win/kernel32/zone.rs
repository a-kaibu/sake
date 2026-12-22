//! 時差の決まりを渡した、世界時と地方時の間の変換 (kernel32 の `SystemTimeToTzSpecificLocalTime`・`TzSpecificLocalTimeToSystemTime`・
//! `GetTimeZoneInformationForYear`・`GetDynamicTimeZoneInformation`) と `GetSystemTimePreciseAsFileTime`。
//!
//! Windows 実機 (guest/zones.golden) で測った:
//! - 夏時間は、標準の時刻と夏の時刻へ切り替える月が両方 0 でないときだけある。無ければ時差は Bias だけで、標準のずれも足さない。
//! - 切り替えの日は、年が 0 なら月の第何の曜日 (5 は最後)、0 でなければその日付だけ (他の年でもその日付と比べる)。
//! - 世界時から変えるときの年は Bias だけで変えた地方時の年で、切り替えは世界時で比べる。地方時から変えるときの年は渡した年で、
//!   切り替えは地方時で比べるので、無い時刻は夏時間、二度ある時刻は夏時間の時刻になる。
//! - 時差は秒の数を 32 ビットで回して数える。表せない切り替えか答えは ERROR_INVALID_PARAMETER で、出力に触れない。
//! - 変換の初めての成功は最後のエラーを 0 にし、その後の成功は変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::clock::{DAY_SECONDS, LARGEST, SECOND, TIME_ZONE_ID_UNKNOWN, ZONE_INFO_LEN, calendar, get_system_time_as_file_time, month_length};
use super::dostime::{days_before, from_fields};
use super::path::ascii_eq;

/// 時差の決まりの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetDynamicTimeZoneInformation", get_dynamic_time_zone_information),
    api!(Kernel32, "GetSystemTimePreciseAsFileTime", get_system_time_as_file_time),
    api!(Kernel32, "GetTimeZoneInformationForYear", get_time_zone_information_for_year),
    api!(Kernel32, "SystemTimeToTzSpecificLocalTime", system_time_to_tz_specific_local_time),
    api!(Kernel32, "TzSpecificLocalTimeToSystemTime", tz_specific_local_time_to_system_time),
];

/// 夏時間の無い時差 (UTC から地方時を引いた分) と、その地域のレジストリの鍵の名前 (guest/zones.golden の `keyed`)。
const FIXED_ZONES: [(i32, &str); 25] = [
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
/// DYNAMIC_TIME_ZONE_INFORMATION の鍵の名前の大きさ (UTF-16 の単位の数) と、全体の大きさ (終わりに旗)。
const KEY_UNITS: usize = 128;
const DYNAMIC_LEN: usize = ZONE_INFO_LEN + 2 * KEY_UNITS + 4;

/// 切り替えの SYSTEMTIME の欄。
type Cut = [u64; 8];

/// 時差の決まり (TIME_ZONE_INFORMATION の名前を除いた欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Zone {
    /// 時差 (UTC から地方時を引いた分)。
    bias: i32,
    /// 標準の時刻へ切り替える時刻 (夏時間の地方時) と、標準のずれ。
    standard: (Cut, i32),
    /// 夏の時刻へ切り替える時刻 (標準の地方時) と、夏のずれ。
    daylight: (Cut, i32),
}

/// 変換の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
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
    #[flux_rs::spec(fn(&[u8; _]) -> Zone)]
    fn of(bytes: &[u8; ZONE_INFO_LEN]) -> Zone {
        let (words, _) = bytes.as_chunks::<4>();
        let word = |at: usize| i32::from_le_bytes(words.get(at).copied().unwrap_or_default());
        Zone { bias: word(0), standard: (cut_at(words, 17), word(21)), daylight: (cut_at(words, 38), word(42)) }
    }

    /// 時刻 `ticks` (`fields` の FILETIME) に使う時差 (分)。
    ///
    /// # 契約
    /// - 拒む: 切り替えの時刻が表せなければ `None`
    /// - 後: 夏時間が無ければ Bias、有ればその時刻の期間のずれも足した値 (32 ビットで回る) @test(sake::guests zones::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Way, &Cut, u64) -> Option<i32>)]
    fn bias_at(self, way: Way, fields: &Cut, ticks: u64) -> Option<i32> {
        let ((standard, standard_bias), (daylight, daylight_bias)) = (self.standard, self.daylight);
        let ([_, standard_month, ..], [_, daylight_month, ..], [own_year, ..]) = (standard, daylight, *fields);
        if standard_month == 0 || daylight_month == 0 {
            return Some(self.bias);
        }
        let (summer_bias, winter_bias) = (self.bias.wrapping_add(daylight_bias), self.bias.wrapping_add(standard_bias));
        let year = match way {
            Way::ToLocal => shifted(ticks, self.bias, Way::ToLocal).map_or(own_year, year_of),
            Way::ToUtc => own_year,
        };
        let edge = |cut: &Cut, before: i32| {
            let local = cut_ticks(cut, year)?.cast_signed();
            Some(match way {
                Way::ToLocal => local.saturating_add(ticks_of(before)),
                Way::ToUtc => local,
            })
        };
        let summer = in_summer(edge(&standard, summer_bias)?, edge(&daylight, winter_bias)?, ticks.cast_signed());
        Some(if summer { summer_bias } else { winter_bias })
    }
}

/// 4 バイトの並び `words` の、`first` 番目からの SYSTEMTIME の欄。
///
/// # 契約
/// - 後: 16 ビットの 8 つの欄 (並びの外は 0) @kani(zone_fields_are_read_in_place)
///
/// 篩型で絞らない: 位置はどの値でも (無ければ 0)
#[flux_rs::spec(fn(&[[u8; 4]], usize) -> [u64; 8])]
fn cut_at(words: &[[u8; 4]], first: usize) -> Cut {
    let mut fields = [0_u64; 8];
    for (pair, word) in fields.as_chunks_mut::<2>().0.iter_mut().zip(words.get(first..).unwrap_or_default()) {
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
#[flux_rs::spec(fn(i64, i64, i64) -> bool)]
const fn in_summer(standard: i64, daylight: i64, at: i64) -> bool {
    if daylight < standard { daylight <= at && at < standard } else { at < standard || daylight <= at }
}

/// 分の時差 `bias` の 100 ナノ秒の数。
///
/// # 契約
/// - 後: 秒の数を 32 ビットで回してから 100 ナノ秒にした値 @kani(shifts_undo_each_other)
///
/// 篩型で絞らない: 時差はどの値でも (掛けるだけ)
#[flux_rs::spec(fn(i32) -> i64)]
fn ticks_of(bias: i32) -> i64 {
    i64::from(bias.wrapping_mul(60)).saturating_mul(SECOND.cast_signed())
}

/// 時刻 `ticks` を時差 `bias` で `way` の向きに動かした時刻。
///
/// # 契約
/// - 拒む: 0 より前か [`LARGEST`] より後なら `None`
/// - 後: 地方時へは時差を引き、世界時へは足した時刻 @kani(shifts_undo_each_other)
///
/// 篩型で絞らない: 時刻と時差はどの値でも (範囲の外は None)
#[flux_rs::spec(fn(u64, i32, Way) -> Option<u64>)]
fn shifted(ticks: u64, bias: i32, way: Way) -> Option<u64> {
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
#[flux_rs::spec(fn(u64) -> u64)]
fn year_of(ticks: u64) -> u64 {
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
#[flux_rs::spec(fn(&Cut, u64) -> Option<u64>)]
fn cut_ticks(cut: &Cut, year: u64) -> Option<u64> {
    let [fixed_year, month, weekday, day, hour, minute, second, milliseconds] = *cut;
    if fixed_year != 0 {
        return from_fields(cut);
    }
    let before = days_before(year, month);
    let day = cut_day(weekday, day, before.saturating_add(1) % 7, month_length(year, month))?;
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
#[flux_rs::spec(fn(u64, u64, u64, u64) -> Option<u64>)]
const fn cut_day(weekday: u64, week: u64, first: u64, length: u64) -> Option<u64> {
    if week == 0 || week > 5 || length < 28 {
        return None;
    }
    let day = (weekday % 7).saturating_add(7).saturating_sub(first) % 7;
    let day = day.saturating_add(1).saturating_add(week.saturating_sub(1).saturating_mul(7));
    Some(if day > length { day.saturating_sub(7) } else { day })
}

/// 二つの変換の手順。`zone` は決まりの番地 (NULL なら今の地方時)、`from` と `to` は SYSTEMTIME の番地。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事 (時刻を決まりより先に読む。guest/rawptrk.golden の zone_and_from)
/// - 後: 冒頭の規則で変えた時刻を `to` に書いて TRUE。初めての成功は最後のエラーを 0 にし、後は変えない。誤った時刻・切り替え・表せない答えは出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Way, (u32, u32, u32)) -> Result<Reply, End>)]
fn convert(ctx: &mut Ctx<'_, '_, Kernel32>, way: Way, (zone, from, to): (u32, u32, u32)) -> Result<Reply, End> {
    let fields = match ctx.read_or_raise::<[u8; 16]>(Va::new(from))? {
        Ok(bytes) => cut_at(bytes.as_chunks::<4>().0, 0),
        Err(reply) => return Ok(reply),
    };
    let zone = if zone == 0 {
        Zone { bias: ctx.env().host.wall().bias, standard: ([0; 8], 0), daylight: ([0; 8], 0) }
    } else {
        match ctx.read_or_raise::<[u8; ZONE_INFO_LEN]>(Va::new(zone))? {
            Ok(bytes) => Zone::of(&bytes),
            Err(reply) => return Ok(reply),
        }
    };
    let answer = from_fields(&fields).and_then(|ticks| shifted(ticks, zone.bias_at(way, &fields, ticks)?, way));
    let Some(ticks) = answer else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if let Err(reply) = ctx.write_or_raise(Va::new(to), &calendar(ticks))? {
        return Ok(reply);
    }
    if !ctx.dll().zones_used {
        ctx.dll_mut().zones_used = true;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `SystemTimeToTzSpecificLocalTime(決まり, 世界時, 地方時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 地方時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn system_time_to_tz_specific_local_time(ctx: &mut Ctx<'_, '_, Kernel32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    convert(ctx, Way::ToLocal, args)
}

/// `TzSpecificLocalTimeToSystemTime(決まり, 地方時, 世界時の出力)`。
///
/// # 契約
/// - 拒む: [`convert`] の拒むもの
/// - 後: 世界時への [`convert`] の答え @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn tz_specific_local_time_to_system_time(ctx: &mut Ctx<'_, '_, Kernel32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    convert(ctx, Way::ToUtc, args)
}

/// Bias だけの TIME_ZONE_INFORMATION。
///
/// # 契約
/// - 後: 始めの 4 バイトが `bias`、他は 0 @kani(zone_fields_are_read_in_place)
///
/// 篩型で絞らない: 時差はどの値でも (書くだけ)
#[flux_rs::spec(fn(i32) -> [u8; _])]
fn plain_info(bias: i32) -> [u8; ZONE_INFO_LEN] {
    let mut info = [0_u8; ZONE_INFO_LEN];
    for (slot, byte) in info.iter_mut().zip(bias.to_le_bytes()) {
        *slot = byte;
    }
    info
}

/// `GetDynamicTimeZoneInformation(出力)`。
///
/// # 契約
/// - 拒む: 夏時間の無い地域の名前を知らない時差は `Unsupported`。書けなければアクセス違反の返事
/// - 後: ホストの時差の決まりと、[`FIXED_ZONES`] の鍵の名前と、夏時間を使う旗 0 を書いて TIME_ZONE_ID_UNKNOWN。最後のエラーは変えない @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_dynamic_time_zone_information(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (u32,)) -> Result<Reply, End> {
    let bias = ctx.env().host.wall().bias;
    let mut key = None;
    for (zone, name) in FIXED_ZONES {
        if zone == bias {
            key = Some(name);
        }
    }
    let key = key.ok_or_else(|| unsupported("GetDynamicTimeZoneInformation", Kernel32Case::UnnamedTimeZone))?;
    let mut info = plain_info(bias).to_vec();
    info.extend(key.encode_utf16().flat_map(u16::to_le_bytes));
    info.resize(DYNAMIC_LEN, 0);
    Ok(ctx.write_or_raise(Va::new(out), &info)?.err().unwrap_or(Reply::Return(TIME_ZONE_ID_UNKNOWN)))
}

/// `GetTimeZoneInformationForYear(年, 地域, 出力)`。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無い、空でない鍵の名前は `Unsupported`。読み書きできなければアクセス違反の返事
/// - 後: NULL の地域はホストの時差、鍵の名前の地域はその時差の決まりを書いて TRUE (夏時間の無い地域なので年によらない。前に渡した地域と違えば読み直し、最後のエラーを 0 にする)。空の鍵の名前は出力に触れず ERROR_FILE_NOT_FOUND で FALSE @test(sake::guests zones::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_time_zone_information_for_year(ctx: &mut Ctx<'_, '_, Kernel32>, (_year, zone, out): (u32, u32, u32)) -> Result<Reply, End> {
    let bias = if zone == 0 {
        ctx.env().host.wall().bias
    } else {
        let bytes = match ctx.read_or_raise::<[u8; DYNAMIC_LEN]>(Va::new(zone))? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        let units = bytes.get(ZONE_INFO_LEN..).unwrap_or_default().as_chunks::<2>().0;
        let key: Vec<u16> = units.iter().map(|pair| u16::from_le_bytes(*pair)).take(KEY_UNITS).take_while(|unit| *unit != 0).collect();
        if key.is_empty() {
            return ctx.fail(WinError::FILE_NOT_FOUND, FALSE);
        }
        let (bias, known) = named_bias(&key).ok_or_else(|| unsupported("GetTimeZoneInformationForYear", Kernel32Case::UnnamedTimeZone))?;
        if ctx.dll().last_zone != Some(known) {
            ctx.dll_mut().last_zone = Some(known);
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        bias
    };
    Ok(ctx.write_or_raise(Va::new(out), &plain_info(bias))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// 鍵の名前 `key` (大文字と小文字を区別しない) の地域の時差。
///
/// # 契約
/// - 拒む: [`FIXED_ZONES`] に無ければ `None`
/// - 後: 表の時差と、表の綴りの名前 @test(sake::guests zones::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> Option<(i32, &str)>)]
fn named_bias(key: &[u16]) -> Option<(i32, &'static str)> {
    for (bias, known) in FIXED_ZONES {
        if ascii_eq(key, known.as_bytes()) {
            return Some((bias, known));
        }
    }
    None
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{cut_ticks, year_of};
    use crate::win::kernel32::dostime::from_fields;

    #[test]
    fn cuts_fall_on_the_named_weekday() {
        for (cut, year, expected) in [
            ([0, 3, 0, 2, 2, 0, 0, 0], 2026, Some([2026, 3, 0, 8, 2, 0, 0, 0])),
            ([0, 10, 0, 5, 2, 0, 0, 0], 2026, Some([2026, 10, 0, 25, 2, 0, 0, 0])),
            ([0, 10, 7, 1, 2, 0, 0, 0], 2026, Some([2026, 10, 0, 4, 2, 0, 0, 0])),
            ([0, 2, 0, 5, 2, 0, 0, 0], 2032, Some([2032, 2, 0, 29, 2, 0, 0, 0])),
            ([0, 13, 0, 1, 2, 0, 0, 0], 2026, None),
            ([0, 10, 0, 6, 2, 0, 0, 0], 2026, None),
            ([2025, 10, 0, 20, 2, 0, 0, 0], 2026, Some([2025, 10, 0, 20, 2, 0, 0, 0])),
        ] {
            assert_eq!(cut_ticks(&cut, year), expected.as_ref().and_then(|fields| from_fields(fields)), "{cut:?}");
        }
        assert_eq!(from_fields(&[2026, 12, 0, 31, 23, 59, 59, 999]).map(year_of), Some(2026));
    }
}
