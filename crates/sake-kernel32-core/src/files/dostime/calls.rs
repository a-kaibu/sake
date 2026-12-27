//! `FileTimeToDosDateTime`・`DosDateTimeToFileTime`・`SystemTimeToFileTime`。変換の規則は [`super`]。

#[cfg(test)]
mod tests;

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{DosTime, from_dos, from_fields, to_dos};
use crate::counts::Word;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 出力に触れず `ERROR_INVALID_PARAMETER` で FALSE。
const fn invalid() -> Answer {
    Answer::fail(WinError::INVALID_PARAMETER, FALSE)
}

/// `FileTimeToDosDateTime`: 次の 2 秒の境目へ切り上げた時刻が 1980 年から 2107 年なら日付と時刻を書いて TRUE。
///
/// # Errors
///
/// 読み書きできない。
///
/// # 契約
/// - 後: 上の通り。外なら出力に触れず `ERROR_INVALID_PARAMETER` で FALSE @test(a_file_time_round_trips_through_dos) @test(sake::guests dostime::the_default_host_matches_windows)
pub fn file_time_to_dos_date_time(mut guest: Guest<'_>, (input, date, time): (Va, Va, Va)) -> Result<Answer, Halt> {
    let ticks = u64::from_le_bytes(guest.read(input)?);
    let Some((dos_date, dos_time)) = to_dos(ticks) else { return Ok(invalid()) };
    guest.write(date, &dos_date.to_le_bytes())?;
    guest.write(time, &dos_time.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `DosDateTimeToFileTime`: 月・日 (その月の長さまで)・時・分・秒が正しければ FILETIME を書いて TRUE。
///
/// # Errors
///
/// 書けない。
///
/// # 契約
/// - 後: 上の通り。誤りなら出力に触れず `ERROR_INVALID_PARAMETER` で FALSE @test(a_file_time_round_trips_through_dos) @test(sake::guests dostime::the_default_host_matches_windows)
pub fn dos_date_time_to_file_time(mut guest: Guest<'_>, (date, time, out): (Number, Number, Va)) -> Result<Answer, Halt> {
    let Some(ticks) = from_dos(DosTime { date: Word(date.0).low(), time: Word(time.0).low() }) else { return Ok(invalid()) };
    guest.write(out, &ticks.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `SystemTimeToFileTime`: 年 (1601 から 30827)・月・日・時・分・秒・ミリ秒が正しければ FILETIME を書いて TRUE (曜日は使わない)。
///
/// # Errors
///
/// 読み書きできない。
///
/// # 契約
/// - 後: 上の通り。誤りなら出力に触れず `ERROR_INVALID_PARAMETER` で FALSE @test(a_system_time_is_checked_before_it_is_written) @test(sake::guests trialmisc::the_default_host_matches_windows)
pub fn system_time_to_file_time(mut guest: Guest<'_>, (input, out): (Va, Va)) -> Result<Answer, Halt> {
    let bytes: [u8; 16] = guest.read(input)?;
    let fields: Vec<u64> = bytes.as_chunks::<2>().0.iter().map(|pair| u64::from(u16::from_le_bytes(*pair))).collect();
    let Some(ticks) = from_fields(&fields) else { return Ok(invalid()) };
    guest.write(out, &ticks.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
