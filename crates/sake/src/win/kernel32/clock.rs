//! 壁時計と時刻の変換 (kernel32 の `GetSystemTimeAsFileTime`・`GetTimeZoneInformation`・
//! `FileTimeToLocalFileTime`・`FileTimeToSystemTime`・`GetSystemTime`・`GetLocalTime`) と、起動からの時計
//! (`GetTickCount64`・`QueryPerformanceFrequency`・`QueryPerformanceCounter`)。
//!
//! 壁時計はホストが読む ([`crate::host::Clock::wall`])。地方時はホストが渡す UTC からのずれ一つで決め、
//! 夏時間の規則は持たない (`GetTimeZoneInformation` は TIME_ZONE_ID_UNKNOWN と、ずれだけの情報を返す)。
//! 暦の計算はグレゴリオ暦を 1601 年から先へ延ばしたもの (guest/clock.golden)。

use crate::guest::Va;
use crate::win::Env;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::win::winmm::timer::{TICK_PHASE_NANOS, tick_count_millis};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use kome::Instant;

/// 時計の関数。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "GetSystemTimeAsFileTime", get_system_time_as_file_time),
    api!(Kernel32, "GetSystemTime", get_system_time),
    api!(Kernel32, "GetLocalTime", get_local_time),
    api!(Kernel32, "GetTimeZoneInformation", get_time_zone_information),
    api!(Kernel32, "FileTimeToLocalFileTime", file_time_to_local_file_time),
    api!(Kernel32, "FileTimeToSystemTime", file_time_to_system_time),
    api!(Kernel32, "LocalFileTimeToFileTime", local_file_time_to_file_time),
    api!(Kernel32, "CompareFileTime", compare_file_time),
    api!(Kernel32, "GetTickCount64", get_tick_count64),
    api!(Kernel32, "QueryPerformanceFrequency", query_performance_frequency),
    api!(Kernel32, "QueryPerformanceCounter", query_performance_counter),
];

/// FILETIME の 1 秒。
pub(in crate::win) const SECOND: u64 = 10_000_000;
/// FILETIME の 1 分。
const MINUTE: i64 = 600_000_000;
/// 1 日の秒の数。
pub(in crate::win) const DAY_SECONDS: u64 = 86_400;
/// `FileTimeToSystemTime` が変えられる最大の FILETIME (符号つきの 64 ビットの最大)。
pub(super) const LARGEST: u64 = 0x7FFF_FFFF_FFFF_FFFF;
/// `TIME_ZONE_INFORMATION` の大きさ。
pub(super) const ZONE_INFO_LEN: usize = 172;
/// 地方時の規則が無い (夏時間を使わない)。
pub(super) const TIME_ZONE_ID_UNKNOWN: u32 = 0;
/// 400 年 (グレゴリオ暦の一巡り) の日の数。
const DAYS_400: u64 = 146_097;
/// 100 年 (400 で割り切れない年から始まる) の日の数。
const DAYS_100: u64 = 36_524;
/// 4 年 (閏年から始まる) の日の数。
const DAYS_4: u64 = 1_461;
/// 平年の各月の日の数。
const MONTH_DAYS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// ゲストの 8 バイトを読む。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事
/// - 後: `addr` の 8 バイト (リトルエンディアン) @test(sake::guests clock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<u64, Reply>, End>)]
fn read_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<u64, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 8]>(Va::new(addr))?.map(u64::from_le_bytes))
}

/// 壁時計の今を書く。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` へホストの壁時計 (1601 年からの 100 ナノ秒、UTC) を書く。書けなければアクセス違反。最後のエラーは変えない @test(sake::guests clock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_system_time_as_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (u32,)) -> Result<Reply, End> {
    let now = ctx.env().host.wall().utc;
    Ok(ctx.write_or_raise(Va::new(out), &file_time(now))?.err().unwrap_or(Reply::Return(0)))
}

/// 1601 年からの 100 ナノ秒 `ticks` の FILETIME。
///
/// # 契約
/// - 後: dwLowDateTime、dwHighDateTime の順の 8 バイト @kani(file_time_is_low_then_high)
///
/// 篩型で絞らない: 時刻は u64 の全ての値をとる
#[flux_rs::sig(fn(u64) -> [u8; 8])]
pub(super) const fn file_time(ticks: u64) -> [u8; 8] {
    ticks.to_le_bytes()
}

/// 地方時の情報を書く。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` の Bias へホストのずれ (UTC - 地方時、分)、名前と日付と他のずれは 0 を書き、TIME_ZONE_ID_UNKNOWN を返し、最後のエラーを 0 にする。書けなければアクセス違反 @test(sake::guests clock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_time_zone_information(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (u32,)) -> Result<Reply, End> {
    let mut info = [0u8; ZONE_INFO_LEN];
    let [b0, b1, b2, b3] = ctx.env().host.wall().bias.to_le_bytes();
    let [i0, i1, i2, i3, ..] = &mut info;
    (*i0, *i1, *i2, *i3) = (b0, b1, b2, b3);
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &info)? {
        return Ok(reply);
    }
    // 成功は最後のエラーを 0 にする (guest/clock.golden の zone.id)。
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TIME_ZONE_ID_UNKNOWN))
}

/// UTC の FILETIME を地方時へ変える。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` へ `input` からホストの今のずれ (分) を引いた値を書いて TRUE (64 ビットで回る)。読めないか書けなければアクセス違反。最後のエラーは変えない @test(sake::guests clock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn file_time_to_local_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, out): (u32, u32)) -> Result<Reply, End> {
    let utc = match read_file_time(ctx, input)? {
        Ok(utc) => utc,
        Err(reply) => return Ok(reply),
    };
    let local = to_local(utc, ctx.env().host.wall().bias);
    Ok(ctx.write_or_raise(Va::new(out), &local.to_le_bytes())?.err().unwrap_or(Reply::Return(TRUE)))
}

/// 地方時の FILETIME を UTC へ変える。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` へ `input` にホストの今のずれ (分) を足した値を書いて TRUE (64 ビットで回る。`input` と `out` は同じ番地でもよい)。読めないか書けなければアクセス違反。最後のエラーは変えない (guest/fileattr.golden の local.*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn local_file_time_to_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, out): (u32, u32)) -> Result<Reply, End> {
    let local = match read_file_time(ctx, input)? {
        Ok(local) => local,
        Err(reply) => return Ok(reply),
    };
    let utc = to_utc(local, ctx.env().host.wall().bias);
    Ok(ctx.write_or_raise(Va::new(out), &utc.to_le_bytes())?.err().unwrap_or(Reply::Return(TRUE)))
}

/// 二つの FILETIME を比べる。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事
/// - 後: 64 ビットの符号なしの値として `first` が小さければ -1、等しければ 0、大きければ 1 を返す。最後のエラーは変えない (guest/fileattr.golden の compare.*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn compare_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (first, second): (u32, u32)) -> Result<Reply, End> {
    let first = match read_file_time(ctx, first)? {
        Ok(time) => time,
        Err(reply) => return Ok(reply),
    };
    let second = match read_file_time(ctx, second)? {
        Ok(time) => time,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(order_of(first, second)))
}

/// CompareFileTime の答え (LONG の -1・0・1 を 32 ビットで)。
///
/// # 契約
/// - 後: `first < second` なら 0xFFFF_FFFF、等しければ 0、大きければ 1 @test(sake::guests fileattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u64, u64) -> u32)]
fn order_of(first: u64, second: u64) -> u32 {
    match first.cmp(&second) {
        core::cmp::Ordering::Less => u32::MAX,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// 地方時の FILETIME に、ずれ (UTC - 地方時、分) を足す ([`to_local`] の逆)。
///
/// # 契約
/// - 後: `local` + `bias` 分 (64 ビットで回る) @test(sake::guests fileattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (ずらすだけ)
#[flux_rs::spec(fn(u64, i32) -> u64)]
fn to_utc(local: u64, bias: i32) -> u64 {
    local.wrapping_add(i64::from(bias).wrapping_mul(MINUTE).cast_unsigned())
}

/// UTC の FILETIME から、ずれ (UTC - 地方時、分) を引く。
///
/// # 契約
/// - 後: `utc` - `bias` 分 (64 ビットで回る) @test(sake::guests clock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (ずらすだけ)
#[flux_rs::spec(fn(u64, i32) -> u64)]
fn to_local(utc: u64, bias: i32) -> u64 {
    utc.wrapping_sub(i64::from(bias).wrapping_mul(MINUTE).cast_unsigned())
}

/// 壁時計の今を UTC の暦の時刻で書く。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` へ壁時計の今の SYSTEMTIME (FileTimeToSystemTime と同じ欄) を書く。最後のエラーは変えない (guest/krkrboot.golden) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_system_time(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (u32,)) -> Result<Reply, End> {
    let now = ctx.env().host.wall().utc;
    Ok(ctx.write_or_raise(Va::new(out), &calendar(now))?.err().unwrap_or(Reply::Return(0)))
}

/// 壁時計の今を地方時の暦の時刻で書く。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: `out` へ壁時計の今からホストのずれを引いた SYSTEMTIME を書く (FileTimeToLocalFileTime と FileTimeToSystemTime を続けたものと同じ)。最後のエラーは変えない (guest/krkrboot.golden) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_local_time(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let now = local_now(ctx);
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &now).or_raise(at)?.err().unwrap_or(Reply::Return(0)))
}

/// 壁時計の今の地方時の SYSTEMTIME。
///
/// # 契約
/// - 後: 壁時計の今からホストのずれを引いた時刻の欄 @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 整数を受け取らず、欄はどの値でも
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> [u8; 16])]
pub(super) fn local_now(ctx: &mut Ctx<'_, '_, Kernel32>) -> [u8; 16] {
    let wall = ctx.env().host.wall();
    calendar(to_local(wall.utc, wall.bias))
}

/// 地方時の今日の (年、月 (1 から)、日 (1 から))。
///
/// # 契約
/// - 後: 壁時計の今からホストのずれを引いた日 @test(sake::guests varday::the_default_host_matches_windows)
/// - 変える: env
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Env) -> (u64, u64, u64))]
pub(in crate::win) fn today(env: &mut Env<'_>) -> (u64, u64, u64) {
    let wall = env.host.wall();
    civil(to_local(wall.utc, wall.bias) / SECOND / DAY_SECONDS)
}

/// 1601 年 1 月 1 日からの日の数を (年、月 (1 から)、日 (1 から)) にする。
///
/// # 契約
/// - 後: グレゴリオ暦の (年、月、日) @test(sake::guests clock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 日数はどの値でも (年月日の範囲は除算と剰余の連鎖で Flux は追えない)
#[flux_rs::spec(fn(u64) -> (u64, u64, u64))]
pub(in crate::win) fn civil(days: u64) -> (u64, u64, u64) {
    let (cycles, rest) = (days / DAYS_400, days % DAYS_400);
    // 400 年の最後の日 (閏年の 12 月 31 日) は 4 つ目の 100 年に入る。
    let centuries = (rest / DAYS_100).min(3);
    let rest = rest.saturating_sub(centuries.saturating_mul(DAYS_100));
    let (quads, rest) = (rest / DAYS_4, rest % DAYS_4);
    let years = (rest / 365).min(3);
    let mut day = rest.saturating_sub(years.saturating_mul(365));
    let year = 1601u64
        .saturating_add(cycles.saturating_mul(400))
        .saturating_add(centuries.saturating_mul(100))
        .saturating_add(quads.saturating_mul(4))
        .saturating_add(years);
    let mut month = 1u64;
    while month < 12 {
        let length = month_length(year, month);
        if day < length {
            break;
        }
        day = day.saturating_sub(length);
        month = month.saturating_add(1);
    }
    (year, month, day.saturating_add(1))
}

/// グレゴリオ暦の閏年か。
///
/// # 契約
/// - 後: 4 で割り切れ 100 で割り切れないか、400 で割り切れれば真 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年はどの値でも (剰余で決めるだけ)
#[flux_rs::spec(fn(u64) -> bool)]
pub(in crate::win) const fn leap(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// 年 `year` の月 `month` (1 から 12) の日の数。
///
/// # 契約
/// - 後: 平年の表の日の数 (閏年の 2 月は 29)。0 と 12 を超える月は 0 @test(sake::guests dostime::the_default_host_matches_windows)
///
/// 篩型で絞らない: 年月はどの値でも (表と剰余で決めるだけ)
#[flux_rs::spec(fn(u64, u64) -> u64)]
pub(in crate::win) fn month_length(year: u64, month: u64) -> u64 {
    let Some(&length) = month.checked_sub(1).and_then(|index| usize::try_from(index).ok()).and_then(|index| MONTH_DAYS.get(index)) else {
        return 0;
    };
    if month == 2 && leap(year) { 29 } else { length }
}

/// 16 ビットの欄 (年は 30828 まで、他は小さい) を詰める。
///
/// # 契約
/// - 後: `value` (16 ビットを超えれば 0xFFFF) のリトルエンディアンの 2 バイト @test(sake::guests clock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (バイトへ並べるだけ)
#[flux_rs::spec(fn(u64) -> [u8; 2])]
fn field(value: u64) -> [u8; 2] {
    u16::try_from(value).unwrap_or(u16::MAX).to_le_bytes()
}

/// FILETIME を暦の時刻 (SYSTEMTIME) にする。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事
/// - 後: `input` が 0x7FFF_FFFF_FFFF_FFFF 以下なら `out` へ年・月・曜日 (日曜が 0)・日・時・分・秒・ミリ秒を書いて TRUE、より大きければ FALSE と ERROR_INVALID_PARAMETER。読めないか書けなければアクセス違反 @test(sake::guests clock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn file_time_to_system_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, out): (u32, u32)) -> Result<Reply, End> {
    let ticks = match read_file_time(ctx, input)? {
        Ok(ticks) => ticks,
        Err(reply) => return Ok(reply),
    };
    if ticks > LARGEST {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    Ok(ctx.write_or_raise(Va::new(out), &calendar(ticks))?.err().unwrap_or(Reply::Return(TRUE)))
}

/// FILETIME の SYSTEMTIME の 16 バイト。
///
/// # 契約
/// - 後: 年・月・曜日 (日曜が 0)・日・時・分・秒・ミリ秒の 16 ビットの欄 @test(sake::guests clock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (分解するだけ)
#[flux_rs::spec(fn(u64) -> [u8; 16])]
pub(super) fn calendar(ticks: u64) -> [u8; 16] {
    let (seconds, fraction) = (ticks / SECOND, ticks % SECOND);
    let (days, of_day) = (seconds / DAY_SECONDS, seconds % DAY_SECONDS);
    let (year, month, day) = civil(days);
    // 1601 年 1 月 1 日は月曜日。
    let weekday = days.saturating_add(1) % 7;
    let parts = [year, month, weekday, day, of_day / 3600, of_day / 60 % 60, of_day % 60, fraction / 10_000];
    let mut bytes = [0u8; 16];
    for (slot, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(parts) {
        *slot = field(value);
    }
    bytes
}

/// GetTickCount (guest/crt/kernelbase.c) と同じ単調時計を 64 ビットで数える。32 ビットの境界では回らず、最後のエラーは変えない。
///
/// # 契約
/// - 拒む: なし
/// - 後: 同じ時計のミリ秒を 64 ビットで返し、最後のエラーを変えない @test(sake::tickcount64 native_clock_invariants_match_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_tick_count64(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return64(tick_count_millis(ctx.now())))
}

/// 高分解能の時計の周波数 (1 秒の数)。Windows 10 以降の実機は 10 MHz (guest/perfcounter.golden の frequency)。
pub(in crate::win) const PERFORMANCE_FREQUENCY: u64 = 10_000_000;
/// 高分解能の時計の 1 刻みのナノ秒。
const PERFORMANCE_TICK_NANOS: u64 = 1_000_000_000 / PERFORMANCE_FREQUENCY;

/// 高分解能の時計の値: GetTickCount と同じ位相を足した kome の時刻を 100 ナノ秒で数える (起動からの時計で、
/// GetTickCount の増え方と 32 ミリ秒より離れない。guest/perfcounter.golden の sleep.near_tick)。
///
/// # 契約
/// - 拒む: なし
/// - 後: (kome の時刻 + 1 ミリ秒) / 100 ナノ秒 (0 にならず、時刻とともに減らない) @test(sake::guests perfcounter::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: kome の時刻はホストが進め、u64 のナノ秒の全ての値をとる (足し算は端で止まる)
#[flux_rs::sig(fn(Instant) -> u64)]
pub(in crate::win) const fn performance_count(now: Instant) -> u64 {
    now.nanos().saturating_add(TICK_PHASE_NANOS) / PERFORMANCE_TICK_NANOS
}

/// 高分解能の時計の周波数を書く。
///
/// # 契約
/// - 拒む: 書けなければ (NULL を含む) アクセス違反の返事
/// - 後: `out` へ 10000000 を 64 ビットで書いて TRUE (揃っていない番地にも書く)。書けなければアクセス違反。最後のエラーは変えない @test(sake::guests perfcounter::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn query_performance_frequency(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (Va,)) -> Result<Reply, End> {
    Ok(ctx.write_or_raise(out, &PERFORMANCE_FREQUENCY.to_le_bytes())?.err().unwrap_or(Reply::Return(TRUE)))
}

/// 高分解能の時計の今の値を書く。
///
/// # 契約
/// - 拒む: 書けなければ (NULL を含む) アクセス違反の返事
/// - 後: `out` へ [`performance_count`] を 64 ビットで書いて TRUE (揃っていない番地にも書く)。書けなければアクセス違反。最後のエラーは変えない @test(sake::guests perfcounter::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn query_performance_counter(ctx: &mut Ctx<'_, '_, Kernel32>, (out,): (Va,)) -> Result<Reply, End> {
    let count = performance_count(ctx.now());
    Ok(ctx.write_or_raise(out, &count.to_le_bytes())?.err().unwrap_or(Reply::Return(TRUE)))
}

#[cfg(kani)]
mod proofs;
