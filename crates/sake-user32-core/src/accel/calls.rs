//! CreateAcceleratorTableA・W、CopyAcceleratorTableA・W、DestroyAcceleratorTable。

use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{DataLength, Haccel};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::rows::{ACCEL_ROW, KeyText, read_row, row_count, written_row};
use super::{Accels, Dropped};
use crate::cases::User32Case;

/// 扱わない使い方の止まり方。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// アクセラレータの表の関数の借りる状態。
pub struct Accelerating<'a> {
    /// 表。
    pub accels: &'a mut Accels,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// A の関数のコードページ。
    pub pages: CodePage,
}

/// ゲストの行 `bytes` から表を作る。
fn made(accels: &mut Accels, text: KeyText, bytes: &[u8]) -> Result<Answer, Halt> {
    let (rows, _) = bytes.as_chunks::<ACCEL_ROW>();
    let rows = rows.iter().map(|row| read_row(text, *row)).collect();
    let handle = accels.insert_made(rows).ok_or(refused(User32Case::AcceleratorHandlesExhausted))?;
    Ok(Answer::new(handle))
}

/// 数 `count` の行のバイトの入れ物。
fn buffer(count: usize) -> Vec<u8> {
    vec![0; count.saturating_mul(ACCEL_ROW)]
}

/// ANSI の行から表を作る。
///
/// # 契約
/// - 拒む: 負の数 (実機は行を読む途中で落ちる。読む番地は測っていない)、ハンドルが尽きれば `Halt`
/// - 後: 数が 0 と 32768 からは NULL と ERROR_INVALID_PARAMETER (行は読まない)。他は行を読んで新しい表のハンドルを返し、最後のエラーは変えない。読めない行は access violation @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
pub fn create_accelerator_table_a(mut state: Accelerating<'_>, (rows, count): (Va, DataLength)) -> Result<Answer, Halt> {
    if count.0.cast_signed() < 0 {
        return Err(refused(User32Case::NegativeAcceleratorCount));
    }
    let Some(count) = row_count(count.0) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    };
    let mut bytes = buffer(count);
    state.guest.read_into(rows, &mut bytes)?;
    made(state.accels, KeyText::Ansi(state.pages), &bytes)
}

/// UTF-16 の行から表を作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Halt`
/// - 後: 数が 0・負・32768 からは NULL と ERROR_INVALID_PARAMETER (行は読まない)。他は行を読んで新しい表のハンドルを返し、最後のエラーは変えない。読めない行は NULL で、最後のエラーは変えない @test(sake::guests accelmake::the_default_host_matches_windows)
pub fn create_accelerator_table_w(mut state: Accelerating<'_>, (rows, count): (Va, DataLength)) -> Result<Answer, Halt> {
    let Some(count) = row_count(count.0) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    };
    let mut bytes = buffer(count);
    match state.guest.read_into(rows, &mut bytes).or_fault()? {
        Ok(()) => made(state.accels, KeyText::Wide, &bytes),
        Err(_) => Ok(Answer::new(0)),
    }
}

/// 表の行を写す。
fn copy(mut state: Accelerating<'_>, text: KeyText, (table, entries, count): (Haccel, Va, DataLength)) -> Result<Answer, Halt> {
    let Some(rows) = state.accels.rows(table.0) else {
        return Ok(Answer::fail(WinError::INVALID_ACCEL_HANDLE, 0));
    };
    let total = u32::try_from(rows.len()).map_err(|_| refused(User32Case::AcceleratorHandlesExhausted))?;
    if entries.get() == 0 {
        return Ok(Answer::new(total));
    }
    if count.0.cast_signed() < 0 {
        return Ok(Answer::fail(WinError::NEGATIVE_ACCEL_COUNT, 0));
    }
    let rows = match usize::try_from(count.0) {
        Ok(wanted) => rows.get(..wanted).absent(Absent::PastEnd, rows),
        Err(_) => rows,
    };
    let bytes: Vec<u8> = rows.iter().flat_map(|row| written_row(text, *row)).collect();
    match state.guest.write(entries, &bytes).or_fault()? {
        Ok(()) => Ok(Answer::new(total.min(count.0))),
        Err(fault) => Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), 0)),
    }
}

/// 表の行を、文字のキーを ANSI にして写す。
///
/// # 契約
/// - 拒む: 触れられないことの外のゲストのメモリの失敗は `Halt`
/// - 後: 表でない値は 0 と ERROR_INVALID_ACCEL_HANDLE。入れ物が NULL なら (数に関わらず) 行の数。負の数と書けない入れ物は 0 と ERROR_NOACCESS。他は min(数, 行の数) の行を [`written_row`] の形で書いてその数を返す @test(sake::guests accelmake::the_default_host_matches_windows) @test(sake::guests japan::accelmake::the_japanese_host_matches_windows)
pub fn copy_accelerator_table_a(state: Accelerating<'_>, args: (Haccel, Va, DataLength)) -> Result<Answer, Halt> {
    let text = KeyText::Ansi(state.pages);
    copy(state, text, args)
}

/// 表の行を、文字のキーを UTF-16 のまま写す。
///
/// # 契約
/// - 拒む: 触れられないことの外のゲストのメモリの失敗は `Halt`
/// - 後: [`copy_accelerator_table_a`] を UTF-16 で @test(sake::guests accelmake::the_default_host_matches_windows)
pub fn copy_accelerator_table_w(state: Accelerating<'_>, args: (Haccel, Va, DataLength)) -> Result<Answer, Halt> {
    copy(state, KeyText::Wide, args)
}

/// 表を消す。
///
/// # 契約
/// - 後: 作った表と、読んだ回数だけ消した資源の表は消えて TRUE。読んだ回数の残る資源の表は FALSE。どちらも最後のエラーは変えない。表でない値は FALSE と ERROR_INVALID_ACCEL_HANDLE @test(sake::guests accelmake::the_default_host_matches_windows)
pub fn destroy_accelerator_table(state: Accelerating<'_>, (table,): (Haccel,)) -> Result<Answer, Halt> {
    Ok(match state.accels.drop_once(table.0) {
        Dropped::Gone => Answer::new(TRUE),
        Dropped::Shared => Answer::new(FALSE),
        Dropped::Missing => Answer::fail(WinError::INVALID_ACCEL_HANDLE, FALSE),
    })
}
