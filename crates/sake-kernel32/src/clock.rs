//! 壁時計、時刻の変換、起動からの時計。
//!
//! kernel32 の `GetSystemTimeAsFileTime`・`GetTimeZoneInformation`・`FileTimeToLocalFileTime`・`FileTimeToSystemTime`・`GetSystemTime`・
//! `GetLocalTime`・`GetTickCount64`・`QueryPerformanceFrequency`・`QueryPerformanceCounter`。
//!
//! 壁時計はホストが読む ([`crate::host::Clock::wall`])。地方時はホストが渡す UTC からのずれ一つで決め、
//! 夏時間の規則は持たない (`GetTimeZoneInformation` は TIME_ZONE_ID_UNKNOWN と、ずれだけの情報を返す)。
//! 暦の計算はグレゴリオ暦を 1601 年から先へ延ばしたもの (guest/clock.golden)。


use sake::win::Env;
use sake::win::api::{Api, api};
use sake::win::kernel32::uptime::uptime;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake_kernel32_core::clock::{calendar, to_local};
pub use sake_kernel32_core::clock::calls::PERFORMANCE_FREQUENCY;
pub use sake_kernel32_core::ticks::performance_count;
use sake_kernel32_core::clock::calls::{
    Clocked, Counting, Wall, compare_file_time, file_time_to_local_file_time, file_time_to_system_time, get_local_time,
    get_system_time, get_system_time_as_file_time, get_tick_count, get_tick_count64, get_time_zone_information, local_file_time_to_file_time,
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
    api!(Kernel32, "GetTickCount", wide pure(uptime) get_tick_count),
    api!(Kernel32, "GetTickCount64", pure(uptime) get_tick_count64),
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
    let page = ctx.parts().1.code_page;
    Clocked { wall, page, guest: memory(ctx) }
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
    sake_kernel32_core::clock::today(wall.utc, wall.bias)
}
