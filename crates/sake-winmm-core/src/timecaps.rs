//! `timeGetDevCaps`: 時計の分解能の範囲 1..1000000 を書く (guest/timecaps.golden)。

use kome::Instant;
use sake_kernel32_core::ticks::time_millis;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};


/// x64 のプログラムの timeGetTime: 実行を始めてからのミリ秒で、最後のエラーを変えない。32 ビットのプログラムのものは kernelbase.dll の
/// コードが持つ。
///
/// # Errors
///
/// 止まらない。
///
/// # 契約
/// - 後: 時刻のミリ秒の下の 32 ビット @test(sake::guests x64tickcount::the_default_host_matches_windows)
pub fn time_get_time(now: Instant, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, u64::from(time_millis(now))))
}

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// timeGetDevCaps の扱わない使い方。
    TimeCapsCase {
        UnwritableBuffer = "書けない入れ物",
    }
}

/// TIMERR_NOERROR と TIMERR_NOCANDO。
const TIMERR_NOERROR: u32 = 0;
const TIMERR_NOCANDO: u32 = 97;
/// TIMECAPS の大きさと、分解能の範囲。
const TIMECAPS_LEN: u32 = 8;
const PERIODS: [u32; 2] = [1, 1_000_000];

/// timeGetDevCaps。
///
/// # 契約
/// - 拒む: 書けない (NULL でない) 入れ物
/// - 後: 大きさが TIMECAPS (8) 以上なら最初の 8 バイトに 1 と 1000000 を書いて TIMERR_NOERROR。小さいか NULL の入れ物は何も書かずに TIMERR_NOCANDO。最後のエラーは変えない @test(prop_the_range_is_written_when_it_fits) @test(sake::guests timecaps::the_default_host_matches_windows)
///
/// # Errors
///
/// 書けない入れ物は拒む。
pub fn time_get_dev_caps(mut guest: Guest<'_>, (caps, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if caps.get() == 0 || size.0 < TIMECAPS_LEN {
        return Ok(Answer::new(TIMERR_NOCANDO));
    }
    let bytes: Vec<u8> = PERIODS.iter().flat_map(|period| period.to_le_bytes()).collect();
    refuse_fault(guest.write(caps, &bytes), TimeCapsCase::UnwritableBuffer)?;
    Ok(Answer::new(TIMERR_NOERROR))
}
