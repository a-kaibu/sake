//! CharNext*・CharPrev* の関数。規則は [`super`] にある。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::ctype::{C3_ALPHA, C3_HIGHSURROGATE, C3_NONSPACING, ctype3};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{CodePageNumber, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Cursor, Marked, Pair, is_lead, next_width, prev_units, prev_width};
use crate::cases::User32Case;

/// CP_ACP。
const CP_ACP: u32 = 0;
/// CP_THREAD_ACP。
const CP_THREAD_ACP: u32 = 3;

/// 先頭のバイトの範囲 (始め, 終わり)。
pub type Leads = &'static [(u8, u8)];

/// 文字を進む・戻る関数の状態。
pub struct View<'a> {
    /// 設定の ANSI コードページ。
    pub ansi: CodePage,
    /// コードページの先頭のバイトの範囲 (使えないコードページは `None`)。
    pub leads: fn(u16, CodePage) -> Option<Leads>,
    /// 呼んだスレッドの CP_THREAD_ACP の指す番号 (Unicode だけの地域は `None`)。
    pub thread_acp: Option<u32>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

// 前の字に付く印の単位か (CharNextW・CharPrevW が飛ばす)。
///
/// # 契約
/// - 後: CT_CTYPE3 が C3_NONSPACING か C3_HIGHSURROGATE で、C3_ALPHA でなければ真 @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests chartype::the_default_host_matches_windows)
fn is_mark(unit: u16) -> bool {
    let kind = ctype3(unit);
    kind & (C3_NONSPACING | C3_HIGHSURROGATE) != 0 && kind & C3_ALPHA == 0
}

/// `at` の一バイト。
fn byte_at(view: &mut View<'_>, at: u32) -> Result<u8, Halt> {
    let [byte] = refuse_fault(view.guest.read::<1>(Va::new(at)), Case::from(User32Case::UnreadableWritableMemory))?;
    Ok(byte)
}

/// `at` の一単位。
fn unit_at(view: &mut View<'_>, at: u32) -> Result<u16, Halt> {
    let bytes = refuse_fault(view.guest.read::<2>(Va::new(at)), Case::from(User32Case::UnreadableWritableMemory))?;
    Ok(u16::from_le_bytes(bytes))
}

/// CharNextA と CharNextExA。
///
/// # 契約
/// - 拒む: NULL と読めないメモリは拒む
/// - 後: 終わりの 0 ならその位置、先頭のバイトと 0 でない次のバイトなら 2 つ後ろ、他は 1 つ後ろ。使えないコードページなら最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows) @test(sake::guests japan::charlower::the_japanese_host_matches_windows)
fn next_byte_char(view: &mut View<'_>, page: u32, text: u32) -> Result<Answer, Halt> {
    if text == 0 {
        return Err(refused(User32Case::UnmeasuredNull));
    }
    let [low, high, ..] = page.to_le_bytes();
    let leads = (view.leads)(u16::from_le_bytes([low, high]), view.ansi);
    let first = byte_at(view, text)?;
    let lead = is_lead(leads.absent(Absent::NotFound, &[]), first);
    // 次のバイトは先頭のバイトのときだけ読む (終わりの 0 の後ろは読まない)。
    let second = if lead { byte_at(view, text.wrapping_add(1))? } else { 0 };
    let next = Cursor(text).forward(next_width(Pair { first, second }, lead)).0;
    Ok(if leads.is_none() { Answer::fail(WinError::INVALID_PARAMETER, next) } else { Answer::new(next) })
}

/// 呼び出したスレッドの渡したコードページの番号の指す番号 。
///
/// # 契約
/// - 拒む: Unicode だけの地域の CP_THREAD_ACP は拒む
/// - 後: CP_THREAD_ACP は設定した地域の ANSI コードページ、他は渡した番号 @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests thrlocale::the_default_host_matches_windows)
fn named(view: &View<'_>, page: u32) -> Result<u32, Halt> {
    let page = if page == CP_THREAD_ACP { view.thread_acp } else { Some(page) };
    page.ok_or_else(|| refused(User32Case::UnicodeOnlyThreadLocale))
}

/// 戻る関数の今の位置。今が初め以前なら戻らないので `None`。
///
/// # 契約
/// - 拒む: NULL の初め
/// - 後: 上の通り @test(characters_step_over_lead_bytes_and_marks)
fn behind((start, current): (Va, Va)) -> Result<Option<Cursor>, Halt> {
    if start.get() == 0 {
        return Err(refused(User32Case::UnmeasuredNull));
    }
    Ok((current > start).then_some(Cursor(current.get())))
}

/// CharPrevA と CharPrevExA。
///
/// # 契約
/// - 拒む: NULL の初めと読めないメモリは拒む
/// - 後: 今が初め以前なら今、他は [`prev_width`] だけ前。使えないコードページで今が初めから 2 バイト以上後ろなら、最後のエラーを ERROR_INVALID_PARAMETER にする @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests japan::charprev::the_japanese_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
fn prev_byte_char(view: &mut View<'_>, page: u32, (start, current): (Va, Va)) -> Result<Answer, Halt> {
    let Some(here) = behind((start, current))? else { return Ok(Answer::new(current.get())) };
    let before = here.back(1).since(Cursor(start.get()));
    let [low, high, ..] = page.to_le_bytes();
    let found = (view.leads)(u16::from_le_bytes([low, high]), view.ansi);
    let leads = found.absent(Absent::NotFound, &[]);
    let mut run = 0u32;
    if !leads.is_empty() {
        while run < before && is_lead(leads, byte_at(view, here.back(2).back(run).0)?) {
            run = run.wrapping_add(1);
        }
    }
    let previous = here.back(prev_width(run)).0;
    Ok(if found.is_none() && before != 0 { Answer::fail(WinError::INVALID_PARAMETER, previous) } else { Answer::new(previous) })
}

/// `CharNextA`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: 扱わない使い方は拒む
/// - 後: 実機の CharNextA と同じ答え @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests charlower::the_default_host_matches_windows) @test(sake::guests japan::charlower::the_japanese_host_matches_windows)
pub fn char_next_a(mut view: View<'_>, (text,): (Va,)) -> Result<Answer, Halt> {
    next_byte_char(&mut view, CP_ACP, text.get())
}

/// `CharNextExA`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: 扱わない使い方は拒む
/// - 後: 実機の CharNextExA と同じ答えと最後のエラー @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
pub fn char_next_ex_a(mut view: View<'_>, (page, text, _flags): (CodePageNumber, Va, Flags)) -> Result<Answer, Halt> {
    let page = named(&view, page.0)?;
    next_byte_char(&mut view, page, text.get())
}

/// `CharPrevA`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: 扱わない使い方は拒む
/// - 後: 実機の CharPrevA と同じ答え @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests charprev::the_default_host_matches_windows) @test(sake::guests japan::charprev::the_japanese_host_matches_windows)
pub fn char_prev_a(mut view: View<'_>, args: (Va, Va)) -> Result<Answer, Halt> {
    prev_byte_char(&mut view, CP_ACP, args)
}

/// `CharPrevExA`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: 扱わない使い方は拒む
/// - 後: 実機の CharPrevExA と同じ答えと最後のエラー @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests charpages::the_default_host_matches_windows) @test(sake::guests charedge::the_default_host_matches_windows)
pub fn char_prev_ex_a(mut view: View<'_>, (page, start, current, _flags): (CodePageNumber, Va, Va, Flags)) -> Result<Answer, Halt> {
    let page = named(&view, page.0)?;
    prev_byte_char(&mut view, page, (start, current))
}

/// `CharNextW`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: NULL と読めないメモリは拒む
/// - 後: 終わりの 0 ならその位置、他は一つ後ろから続く印 ([`is_mark`]) を全て飛ばした位置 @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn char_next_w(mut view: View<'_>, (text,): (Va,)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return Err(refused(User32Case::UnmeasuredNull));
    }
    if unit_at(&mut view, text.get())? == 0 {
        return Ok(Answer::new(text.get()));
    }
    let mut next = text.wrapping_add(2);
    while is_mark(unit_at(&mut view, next.get())?) {
        next = next.wrapping_add(2);
    }
    Ok(Answer::new(next.get()))
}

/// `CharPrevW`。
///
/// # Errors
///
/// 扱わない使い方と読めないメモリ。
///
/// # 契約
/// - 拒む: NULL の初め、初めと今の間が奇数のバイト、読めないメモリは拒む
/// - 後: 今が初め以前なら今、他は今の前に続く印 ([`is_mark`]) の数から [`prev_units`] 単位だけ前 @test(characters_step_over_lead_bytes_and_marks) @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn char_prev_w(mut view: View<'_>, (start, current): (Va, Va)) -> Result<Answer, Halt> {
    let Some(here) = behind((start, current))? else { return Ok(Answer::new(current.get())) };
    let span = here.since(Cursor(start.get()));
    if span & 1 != 0 {
        return Err(refused(User32Case::OddCharPrevSpan));
    }
    let len = span >> 1;
    let mut marks = 0u32;
    while marks < len && is_mark(unit_at(&mut view, here.back_units(marks.wrapping_add(1)).0)?) {
        marks = marks.wrapping_add(1);
    }
    Ok(Answer::new(here.back_units(prev_units(Marked { len, marks })).0))
}
