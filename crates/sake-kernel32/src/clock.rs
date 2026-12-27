//! 壁時計、時刻の変換、起動からの時計。
//!
//! kernel32 の `GetSystemTimeAsFileTime`・`GetTimeZoneInformation`・`FileTimeToLocalFileTime`・`FileTimeToSystemTime`・`GetSystemTime`・
//! `GetLocalTime`・`GetTickCount64`・`QueryPerformanceFrequency`・`QueryPerformanceCounter`。
//!
//! 壁時計はホストが読む ([`crate::host::Clock::wall`])。地方時はホストが渡す UTC からのずれ一つで決め、
//! 夏時間の規則は持たない (`GetTimeZoneInformation` は TIME_ZONE_ID_UNKNOWN と、ずれだけの情報を返す)。
//! 暦の計算はグレゴリオ暦を 1601 年から先へ延ばしたもの (guest/clock.golden)。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Per;
use sake::win::{Env, Reply};
use sake::win::api::{Api, api};
use sake::end::End;
use sake::win::ticks::{TICK_PHASE_NANOS, tick_count_millis};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use kome::Instant;
use sake_variant::calendar::{DAY_SECONDS, civil};
use sake_kernel32_core::clock::{SECOND, calendar, to_local};
pub use sake_kernel32_core::clock::calls::PERFORMANCE_FREQUENCY;
use sake_kernel32_core::clock::calls::{
    Clocked, Counting, Wall, compare_file_time, file_time_to_local_file_time, file_time_to_system_time, get_local_time,
    get_system_time, get_system_time_as_file_time, get_time_zone_information, local_file_time_to_file_time,
    query_performance_counter, query_performance_frequency,
};

use crate::memory_of as memory;

/// 時計の関数。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "GetSystemTimeAsFileTime", pure(clocked) get_system_time_as_file_time),
    api!(Kernel32, "GetSystemTime", pure(clocked) get_system_time),
    api!(Kernel32, "GetLocalTime", pure(clocked) get_local_time),
    api!(Kernel32, "GetTimeZoneInformation", pure(clocked) get_time_zone_information),
    api!(Kernel32, "FileTimeToLocalFileTime", pure(clocked) file_time_to_local_file_time),
    api!(Kernel32, "FileTimeToSystemTime", pure(memory) file_time_to_system_time),
    api!(Kernel32, "LocalFileTimeToFileTime", pure(clocked) local_file_time_to_file_time),
    api!(Kernel32, "CompareFileTime", pure(memory) compare_file_time),
    api!(Kernel32, "GetTickCount", wide get_tick_count),
    api!(Kernel32, "GetTickCount64", portable get_tick_count64),
    api!(Kernel32, "QueryPerformanceFrequency", pure(memory) query_performance_frequency),
    api!(Kernel32, "QueryPerformanceCounter", pure(counting) query_performance_counter),
];

/// ホストの壁時計の今。
fn wall(env: &mut Env<'_>) -> Wall {
    let wall = env.host.wall();
    Wall { utc: wall.utc, bias: wall.bias }
}

/// 壁時計を読む関数の借りる状態。
pub(crate) fn clocked<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Clocked<'a> {
    let wall = wall(ctx.env());
    Clocked { wall, guest: memory(ctx) }
}

/// 高分解能の時計の値を書く関数の借りる状態。
fn counting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Counting<'a> {
    let count = performance_count(ctx.now());
    Counting { count, guest: memory(ctx) }
}

/// 壁時計の今の地方時の SYSTEMTIME。
///
/// # 契約
/// - 後: 壁時計の今からホストのずれを引いた時刻の欄 @test(sake::guests datefmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> [u8; 16])]
pub fn local_now(ctx: &mut Ctx<'_, '_, Kernel32>) -> [u8; 16] {
    let wall = ctx.env().host.wall();
    calendar(to_local(wall.utc, wall.bias))
}

/// 地方時の今日の (年、月 (1 から)、日 (1 から))。
///
/// # 契約
/// - 後: 壁時計の今からホストのずれを引いた日 @test(sake::guests varday::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Env) -> (u64, u64, u64))]
pub fn today(env: &mut Env<'_>) -> (u64, u64, u64) {
    let wall = env.host.wall();
    civil(Per { value: Per { value: to_local(wall.utc, wall.bias), unit: SECOND }.whole(), unit: DAY_SECONDS }.whole())
}

/// x64 のプログラムの GetTickCount: [`get_tick_count64`] の下の 32 ビット。32 ビットのプログラムのものは kernelbase.dll のコードが持つ。
///
/// # 契約
/// - 後: 同じ時計のミリ秒の下の 32 ビットを返し、最後のエラーを変えない @test(sake::guests x64system::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_tick_count(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    let (low, _) = sake::win::ticks::return_words_64(tick_count_millis(ctx.now()));
    Ok(Reply::Return64(u64::from(low)))
}

/// GetTickCount (guest/crt/kernelbase.c) と同じ単調時計を 64 ビットで数える。32 ビットの境界では回らず、最後のエラーは変えない。
///
/// # 契約
/// - 後: 同じ時計のミリ秒を 64 ビットで返し、最後のエラーを変えない @test(sake::tickcount64 native_clock_invariants_match_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_tick_count64(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return64(tick_count_millis(ctx.now())))
}

/// 高分解能の時計の 1 刻みのナノ秒。
const PERFORMANCE_TICK_NANOS: u64 = 1_000_000_000 / PERFORMANCE_FREQUENCY;

/// 高分解能の時計の値: GetTickCount と同じ位相を足した kome の時刻を 100 ナノ秒で数える (起動からの時計で、
/// GetTickCount の増え方と 32 ミリ秒より離れない。guest/perfcounter.golden の sleep.near_tick)。
///
/// # 契約
/// - 後: (kome の時刻 + 1 ミリ秒) / 100 ナノ秒 (0 にならず、時刻とともに減らない) @test(sake::guests perfcounter::the_default_host_matches_windows)
#[must_use]
pub const fn performance_count(now: Instant) -> u64 {
    Per { value: Tally { sum: now.nanos(), more: TICK_PHASE_NANOS }.total(), unit: PERFORMANCE_TICK_NANOS }.whole()
}

