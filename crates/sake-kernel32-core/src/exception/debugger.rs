//! デバッガへの文字列 (`OutputDebugStringA`・`OutputDebugStringW`)。
//!
//! Windows は終わりの 0 まで読んだ文字列を、デバッガが受け取る例外として起こす。デバッガが無ければ、その例外を自分の枠の中で
//! 捕まえて戻る (guest/dbgstrw.golden・dbgstra.golden)。sake のプロセスにはデバッガが付かない (`IsDebuggerPresent` は 0) ので、
//! ゲストに見えるのは、文字列を読むときのアクセス違反と、ベクタ化されたハンドラの見る例外 (guest/dbgstrv.golden・dbgstrb.golden) になる。
//! 例外の配送は [`super::print`]。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::{Answer, Halt, Step};

use super::print::{Printed, Text};
use super::raising::{Raising, guest};
use super::requests::{RAISE_SITE, Request};
use super::thread::surely;
use crate::cases::Kernel32Case;
use crate::codepage::ansi;
use crate::counts::RoundUp;
use crate::memory::regions::At;
use crate::strings::length;
use crate::thread::leaving::{Departure, Leave, Turn, away};

/// 文字列の分のヒープを取れない。
fn exhausted() -> Halt {
    Halt::Refused(Kernel32Case::DebugStringMemory.into())
}

/// 終わりの 0 を含む単位の数。
fn with_end(units: usize) -> Result<u32, Halt> {
    u32::try_from(units).ok().and_then(|len| len.checked_add(1)).ok_or_else(exhausted)
}

/// プロセスのヒープの、0 で埋めた `size` バイト。
fn held(state: &mut dyn Raising, size: u32) -> Result<u32, Halt> {
    state.heap().take(size, true)?.ok_or_else(exhausted)
}

/// 例外の番地。
fn site(state: &dyn Raising) -> u32 {
    At { base: state.entry().get(), offset: RAISE_SITE }.address()
}

/// UTF-16 の文字列 `text` (終わりの 0 を除いて `length` 単位) の例外。ANSI の文字列 (NULL なら空の UTF-16 の文字列も) をプロセスのヒープに置く。
fn wide_text(state: &mut dyn Raising, text: Va, length: u32) -> Result<Printed, Halt> {
    let bytes = guest(state).read_vec(text, sake_num::host_len(length).saturating_mul(2))?;
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let bytes = ansi(&units, state.code_page()).ok_or(Halt::Refused(Kernel32Case::CharNotIn1252.into()))?;
    let count = with_end(bytes.len())?;
    // ANSI の文字列の後ろの 2 の境に、NULL の代わりの空の UTF-16 の文字列を置く。
    let empty = (RoundUp { value: count, unit: 2 }).apply().ok_or_else(exhausted)?;
    let at = held(state, empty.checked_add(2).ok_or_else(exhausted)?)?;
    surely(guest(state).write(Va::new(at), &bytes), "ヒープへ書けない")?;
    let wide = match text.get() {
        0 => Text { at: At { base: at, offset: empty }.address(), count: 1 },
        text => Text { at: text, count: with_end(units.len())? },
    };
    Ok(Printed { wide: Some(wide), ansi: Text { at, count }, held: Some(at), address: site(state) })
}

/// ANSI の文字列 `text` (終わりの 0 を除いて `length` バイト) の例外。NULL なら空の文字列をプロセスのヒープに置く。
fn ansi_text(state: &mut dyn Raising, text: Va, length: u32) -> Result<Printed, Halt> {
    let held = if text.get() == 0 { Some(held(state, 1)?) } else { None };
    let ansi = Text { at: held.absent(Absent::Omitted, text.get()), count: length.wrapping_add(1) };
    Ok(Printed { wide: None, ansi, held, address: site(state) })
}

/// 見るハンドラがあれば `printed` の例外を配り、無ければ戻る。
fn shown(state: &mut dyn Raising, printed: impl FnOnce(&mut dyn Raising) -> Result<Printed, Halt>) -> Result<Turn, Halt> {
    if !state.watched() {
        return Ok(Step::Done(Answer::new(0)));
    }
    Ok(away(Departure::Deliver(Request::Print(printed(state)?))))
}

/// `OutputDebugStringA(lpOutputString)`。
///
/// # 契約
/// - 拒む: ヒープが尽きれば扱わない
/// - 後: 文字列を終わりの 0 まで読み、ベクタ化された例外のハンドラがあれば文字列の例外を配り、無ければ戻る。NULL は長さ 1 の空の文字列で、番地は NULL でない。最後のエラーは変えない @test(a_watched_string_is_shown_whole) @test(sake::guests dbgstra::the_default_host_matches_windows) @test(sake::guests dbgstrb::the_default_host_matches_windows)
pub struct OutputDebugStringA;

impl Leave for OutputDebugStringA {
    type Args = (Va,);
    type State<'a> = &'a mut dyn Raising;

    fn leave(state: &mut dyn Raising, (text,): (Va,)) -> Result<Turn, Halt> {
        let units = if text.get() == 0 { 0 } else { length::<1>(&mut guest(state), text)? };
        shown(state, |state| ansi_text(state, text, units))
    }
}

/// `OutputDebugStringW(lpOutputString)`。
///
/// # 契約
/// - 拒む: ANSI のコードページにできない文字 (1252 の、測っていない文字) と、ヒープが尽きたときは扱わない
/// - 後: [`OutputDebugStringA`] と同じで、例外は UTF-16 の文字列と ANSI にした文字列の両方を持つ @test(a_watched_string_is_shown_whole) @test(sake::guests dbgstrw::the_default_host_matches_windows) @test(sake::guests dbgstrv::the_default_host_matches_windows)
pub struct OutputDebugStringW;

impl Leave for OutputDebugStringW {
    type Args = (Va,);
    type State<'a> = &'a mut dyn Raising;

    fn leave(state: &mut dyn Raising, (text,): (Va,)) -> Result<Turn, Halt> {
        let units = if text.get() == 0 { 0 } else { length::<2>(&mut guest(state), text)? };
        shown(state, |state| wide_text(state, text, units))
    }
}
