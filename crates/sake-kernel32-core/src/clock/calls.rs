//! 壁時計と時刻の変換、高分解能の時計の関数。
//!
//! `GetSystemTimeAsFileTime`・`GetSystemTime`・`GetLocalTime`・`GetTimeZoneInformation`・
//! `FileTimeToLocalFileTime`・`LocalFileTimeToFileTime`・`FileTimeToSystemTime`・`CompareFileTime`・`QueryPerformanceFrequency`・
//! `QueryPerformanceCounter`。
//!
//! 壁時計はホストが読んで渡す。地方時はホストが渡す UTC からのずれ一つで決め、夏時間の規則は持たない
//! (`GetTimeZoneInformation` は `TIME_ZONE_ID_UNKNOWN` と、ずれだけの情報を返す)。

#[cfg(test)]
mod tests;

use crate::codepage::CodePage;
use crate::ticks::return_words_64;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::zone::zone_info;
use super::{LARGEST, Times, calendar, file_time, order_of, to_local, to_utc};

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 地方時の規則が無い (夏時間を使わない)。
pub const TIME_ZONE_ID_UNKNOWN: u32 = 0;

/// 高分解能の時計の周波数 (1 秒の数)。Windows 10 以降の実機は 10 MHz (guest/perfcounter.golden の frequency)。
pub const PERFORMANCE_FREQUENCY: u64 = 10_000_000;

/// 壁時計の今。
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    /// 1601 年からの 100 ナノ秒 (UTC)。
    pub utc: u64,
    /// UTC - 地方時 (分)。
    pub bias: i32,
}

/// 壁時計を読む関数の借りる状態。
pub struct Clocked<'a> {
    /// 壁時計の今。
    pub wall: Wall,
    /// 表示の言語 (ANSI コードページ)。
    pub page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 高分解能の時計の今の値を書く関数の借りる状態。
pub struct Counting<'a> {
    /// 高分解能の時計の今の値。
    pub count: u64,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 起動からの時計を返す関数の借りる状態。
pub trait Uptime {
    /// 時計の割り込みの格子の上の、起動からのミリ秒。
    fn millis(&self) -> u64;
}

/// x64 のプログラムの `GetTickCount`: [`get_tick_count64`] の下の 32 ビット。32 ビットのプログラムのものは kernelbase.dll のコードが持つ。
///
/// # Errors
///
/// 止まらない。
///
/// # 契約
/// - 後: 同じ時計のミリ秒の下の 32 ビットを返し、最後のエラーを変えない @test(the_tick_counts_share_one_clock) @test(sake::guests x64system::the_default_host_matches_windows)
pub fn get_tick_count(state: &dyn Uptime, (): ()) -> Result<Answer, Halt> {
    let (low, _) = return_words_64(state.millis());
    Ok(Answer::wide(None, u64::from(low)))
}

/// `GetTickCount64`: `GetTickCount` (guest/crt/kernelbase.c) と同じ単調時計を 64 ビットで数える。32 ビットの境界では回らない。
///
/// # Errors
///
/// 止まらない。
///
/// # 契約
/// - 後: 同じ時計のミリ秒を 64 ビットで返し、最後のエラーを変えない @test(the_tick_counts_share_one_clock) @test(sake::tickcount64 native_clock_invariants_match_windows)
pub fn get_tick_count64(state: &dyn Uptime, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, state.millis()))
}

/// ゲストの 8 バイトの時刻。
fn time(guest: &mut Guest<'_>, at: Va) -> Result<u64, Halt> {
    guest.read(at).map(u64::from_le_bytes)
}

/// `GetSystemTimeAsFileTime`: 壁時計の今 (UTC) を書く。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 上の通り。最後のエラーは変えない @test(the_wall_clock_is_written_in_each_form) @test(sake::guests clock::the_default_host_matches_windows)
pub fn get_system_time_as_file_time(mut state: Clocked<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    state.guest.write(out, &file_time(state.wall.utc))?;
    Ok(Answer::new(0))
}

/// `GetSystemTime`: 壁時計の今を UTC の暦の時刻で書く。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 上の通り (guest/krkrboot.golden) @test(the_wall_clock_is_written_in_each_form) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
pub fn get_system_time(mut state: Clocked<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    state.guest.write(out, &calendar(state.wall.utc))?;
    Ok(Answer::new(0))
}

/// `GetLocalTime`: 壁時計の今を地方時の暦の時刻で書く。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 上の通り (guest/krkrboot.golden) @test(the_wall_clock_is_written_in_each_form) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
pub fn get_local_time(mut state: Clocked<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    state.guest.write(out, &calendar(to_local(state.wall.utc, state.wall.bias)))?;
    Ok(Answer::new(0))
}

/// `GetTimeZoneInformation`: Bias にずれ (UTC - 地方時、分) と地域の名前を書き、日付と他のずれは 0 にして `TIME_ZONE_ID_UNKNOWN` を返す。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 上の通り。成功は最後のエラーを 0 にする (guest/clock.golden の zone.id) @test(the_wall_clock_is_written_in_each_form) @test(sake::guests clock::the_default_host_matches_windows)
pub fn get_time_zone_information(mut state: Clocked<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    let info = zone_info(state.wall.bias, state.page);
    state.guest.write(out, &info)?;
    Ok(Answer::fail(WinError::SUCCESS, TIME_ZONE_ID_UNKNOWN))
}

/// `FileTimeToLocalFileTime`: `input` からずれを引いた値を書いて TRUE (64 ビットで回る)。
///
/// # Errors
///
/// 読み書きできない。
///
/// # 契約
/// - 後: 上の通り @test(local_time_and_back_is_the_same_time) @test(sake::guests clock::the_default_host_matches_windows)
pub fn file_time_to_local_file_time(mut state: Clocked<'_>, (input, out): (Va, Va)) -> Result<Answer, Halt> {
    let utc = time(&mut state.guest, input)?;
    state.guest.write(out, &to_local(utc, state.wall.bias).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `LocalFileTimeToFileTime`: `input` にずれを足した値を書いて TRUE (64 ビットで回る。`input` と `out` は同じ番地でもよい)。
///
/// # Errors
///
/// 読み書きできない。
///
/// # 契約
/// - 後: 上の通り (guest/fileattr.golden の local.*) @test(local_time_and_back_is_the_same_time) @test(sake::guests fileattr::the_default_host_matches_windows)
pub fn local_file_time_to_file_time(mut state: Clocked<'_>, (input, out): (Va, Va)) -> Result<Answer, Halt> {
    let local = time(&mut state.guest, input)?;
    state.guest.write(out, &to_utc(local, state.wall.bias).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `FileTimeToSystemTime`: `input` が [`LARGEST`] 以下なら暦の時刻を書いて TRUE、より大きければ FALSE と `ERROR_INVALID_PARAMETER`。
///
/// # Errors
///
/// 読み書きできない。
///
/// # 契約
/// - 後: 上の通り @test(only_times_below_the_sign_bit_have_a_calendar) @test(sake::guests clock::the_default_host_matches_windows)
pub fn file_time_to_system_time(mut guest: Guest<'_>, (input, out): (Va, Va)) -> Result<Answer, Halt> {
    let ticks = time(&mut guest, input)?;
    if ticks > LARGEST {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    guest.write(out, &calendar(ticks))?;
    Ok(Answer::new(TRUE))
}

/// `CompareFileTime`: 64 ビットの符号なしの値として比べ、-1・0・1 を返す。
///
/// # Errors
///
/// 読めない。
///
/// # 契約
/// - 後: 上の通り (guest/fileattr.golden の compare.*) @test(local_time_and_back_is_the_same_time) @test(sake::guests fileattr::the_default_host_matches_windows)
pub fn compare_file_time(mut guest: Guest<'_>, (first, second): (Va, Va)) -> Result<Answer, Halt> {
    let first = time(&mut guest, first)?;
    let second = time(&mut guest, second)?;
    Ok(Answer::new(order_of(Times { first, second })))
}

/// `QueryPerformanceFrequency`: [`PERFORMANCE_FREQUENCY`] を 64 ビットで書いて TRUE (揃っていない番地にも書く)。
///
/// # Errors
///
/// 書けない (NULL を含む)。
///
/// # 契約
/// - 後: 上の通り @test(the_counter_and_its_frequency_are_written) @test(sake::guests perfcounter::the_default_host_matches_windows)
pub fn query_performance_frequency(mut guest: Guest<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    guest.write(out, &PERFORMANCE_FREQUENCY.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `QueryPerformanceCounter`: 高分解能の時計の今の値を 64 ビットで書いて TRUE (揃っていない番地にも書く)。
///
/// # Errors
///
/// 書けない (NULL を含む)。
///
/// # 契約
/// - 後: 上の通り @test(the_counter_and_its_frequency_are_written) @test(sake::guests perfcounter::the_default_host_matches_windows)
pub fn query_performance_counter(mut state: Counting<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    state.guest.write(out, &state.count.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// 止まっていた時間を除く経過時間の関数の借りる状態。
pub struct Unbiased<'a> {
    /// 時計の割り込みの格子の上の、起動からのミリ秒。
    pub millis: u64,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 1 ミリ秒の 100 ナノ秒の数。
const TENTHS_PER_MILLI: u64 = 10_000;

/// `QueryUnbiasedInterruptTime(出力先)`。sake は眠らないので、起動からの時間そのもの。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: NULL の出力先は FALSE と ERROR_INVALID_PARAMETER。他は 100 ナノ秒の単位の経過時間を書いて TRUE で、最後のエラーは変えない @test(the_unbiased_time_counts_tenths) @test(sake::guests sysq::the_default_host_matches_windows)
pub fn query_unbiased_interrupt_time(mut state: Unbiased<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    state.guest.write(out, &state.millis.saturating_mul(TENTHS_PER_MILLI).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
