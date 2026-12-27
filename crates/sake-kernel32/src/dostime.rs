//! FILETIME と DOS の日時 (FAT の 16 ビットの日付と時刻) の変換 (kernel32 の `FileTimeToDosDateTime`・
//! `DosDateTimeToFileTime`) と、暦の時刻 (SYSTEMTIME) から FILETIME への変換 (`SystemTimeToFileTime`)。
//!
//! DOS の日付は (年 - 1980) << 9 | 月 << 5 | 日、時刻は 時 << 11 | 分 << 5 | 秒 / 2。地方時と UTC の変換はしない
//! (どちらも渡された値をそのまま暦にする)。FILETIME から DOS へは次の 2 秒の境目へ切り上げてから変える
//! (guest/dostime.golden の to.odd・to.fraction・to.before)。

use sake_kernel32_core::files::dostime::{DosTime, from_dos, from_fields, to_dos};
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::Number;
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;

/// DOS の日時の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "FileTimeToDosDateTime", portable file_time_to_dos_date_time),
    api!(Kernel32, "DosDateTimeToFileTime", portable dos_date_time_to_file_time),
    api!(Kernel32, "SystemTimeToFileTime", portable system_time_to_file_time),
];

/// FILETIME を DOS の日付と時刻にする。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事
/// - 後: 次の 2 秒の境目へ切り上げた時刻が 1980 年から 2107 年なら日付と時刻を書いて TRUE (最後のエラーは変えない)、外なら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests dostime::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn file_time_to_dos_date_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, date, time): (Va, Va, Va)) -> Result<Reply, End> {
    let ticks = match ctx.read_or_raise::<[u8; 8]>(input)? {
        Ok(bytes) => u64::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let Some((dos_date, dos_time)) = to_dos(ticks) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    if let Err(reply) = ctx.write_or_raise(date, &dos_date.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(time, &dos_time.to_le_bytes())?, Reply::Return(TRUE)))
}

/// DOS の日付と時刻を FILETIME にする。
///
/// # 契約
/// - 拒む: ゲストのメモリへ書けなければアクセス違反の返事
/// - 後: 月・日 (その月の長さまで)・時・分・秒が正しければ FILETIME を書いて TRUE (最後のエラーは変えない)、誤りなら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests dostime::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Number, Va)) -> Result<Reply, End>)]
fn dos_date_time_to_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (date, time, out): (Number, Number, Va)) -> Result<Reply, End> {
    let Some(ticks) = from_dos(DosTime { date: date.0 & 0xFFFF, time: time.0 & 0xFFFF }) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    Ok(Reply::after(ctx.write_or_raise(out, &ticks.to_le_bytes())?, Reply::Return(TRUE)))
}

/// 暦の時刻 (SYSTEMTIME) を FILETIME にする。曜日の欄は使わない。
///
/// # 契約
/// - 拒む: ゲストのメモリを読み書きできなければアクセス違反の返事
/// - 後: 年 (1601 から 30827)・月・日 (その月の長さまで)・時・分・秒・ミリ秒が正しければ FILETIME を書いて TRUE (最後のエラーは変えない)、誤りなら出力に触れず ERROR_INVALID_PARAMETER で FALSE @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn system_time_to_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (input, out): (Va, Va)) -> Result<Reply, End> {
    let fields = match ctx.read_or_raise::<[u8; 16]>(input)? {
        Ok(bytes) => bytes.as_chunks::<2>().0.iter().map(|pair| u64::from(u16::from_le_bytes(*pair))).collect::<Vec<u64>>(),
        Err(reply) => return Ok(reply),
    };
    let Some(ticks) = from_fields(&fields) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    Ok(Reply::after(ctx.write_or_raise(out, &ticks.to_le_bytes())?, Reply::Return(TRUE)))
}
