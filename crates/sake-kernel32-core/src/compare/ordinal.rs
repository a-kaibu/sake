//! 番号の順の比べ方 (kernel32 の `CompareStringOrdinal`)。
//!
//! Windows 実機 (guest/localeids.golden の ordinal) で測った: UTF-16 の単位を番号の順に比べ、大文字と小文字を区別しなければ
//! 各単位を大文字 (LCMAP_UPPERCASE と同じ写し) にしてから比べる。サロゲートも一単位ずつ。同じ所まで同じなら短い方が前。
//! 違う単位より後ろは読まない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use core::cmp::Ordering;

use sake_winapi::args::{Bool32, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::compare::cstr;
use crate::counts::{Remaining, Twice};
use crate::ctype::upper;
use crate::memory::regions::At as Offset;

/// 終わりの 0 まで読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;

/// 単位の並び `one` と `two` の順。
///
/// # 契約
/// - 後: 初めに違う単位の番号の順 (`fold` なら [`upper`] にした番号)。違う単位が無ければ長さの順 @kani(ordinal_order) @test(sake::guests localeids::the_default_host_matches_windows)
fn order(one: &[u16], two: &[u16], fold: bool) -> Ordering {
    if fold { one.iter().map(|unit| upper(*unit)).cmp(two.iter().map(|unit| upper(*unit))) } else { one.cmp(two) }
}

/// 比べる文字列の引数。
#[derive(Clone, Copy)]
struct Text {
    /// 番地。
    at: Va,
    /// 単位の数。
    count: u32,
}

/// 番地 `at` と長さの引数 `length` の文字列。長さが -1 なら終わりの 0 の前まで数える。NULL の番地と -1 より小さい長さは `None`。
fn measured(guest: &mut Guest<'_>, at: Va, length: u32) -> Result<Option<Text>, Halt> {
    let signed = length.cast_signed();
    if at.get() == 0 || signed < -1 {
        return Ok(None);
    }
    if signed >= 0 {
        return Ok(Some(Text { at, count: length }));
    }
    let too_long = || Halt::Refused(Kernel32Case::TextTooLong.into());
    let text = guest.wide_string(at, MAX_TEXT)?.ok_or_else(too_long)?;
    let count = u32::try_from(text.len()).map_err(|_| too_long())?;
    Ok(Some(Text { at, count }))
}

/// 一度に読む単位の数。
const CHUNK: u32 = 64;

/// 引数: 一つ目、その長さ、二つ目、その長さ、大文字と小文字を区別しないか。
pub type Args = (Va, DataLength, Va, DataLength, Bool32);

const INVALID: Answer = Answer::fail(WinError::INVALID_PARAMETER, 0);

/// `CompareStringOrdinal(一つ目, その長さ, 二つ目, その長さ, 大文字と小文字を区別しないか)`。
///
/// # 契約
/// - 拒む: 長さが -1 で長すぎる文字列は扱わない。違う単位までに読めない所があればアクセス違反の例外
/// - 後: 前なら 1、同じなら 2、後なら 3 で、最後のエラーは変えない。NULL の文字列・-1 より小さい長さ・0 と 1 の他の旗は 0 と ERROR_INVALID_PARAMETER @test(the_order_of_memory_matches_the_order_of_the_units) @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
///
/// # Errors
/// 長すぎる文字列と読めない番地。
pub fn compare_string_ordinal(mut guest: Guest<'_>, (one, one_length, two, two_length, fold): Args) -> Result<Answer, Halt> {
    if fold.0 > 1 || two.get() == 0 || two_length.0.cast_signed() < -1 {
        return Ok(INVALID);
    }
    let Some(one) = measured(&mut guest, one, one_length.0)? else { return Ok(INVALID) };
    let Some(two) = measured(&mut guest, two, two_length.0)? else { return Ok(INVALID) };
    let shared = one.count.min(two.count);
    let mut done = 0_u32;
    // まとめて読めなければ、違う単位が読めない所より前にあるかを一単位ずつ確かめる。
    let mut step = CHUNK;
    while done < shared {
        let count = step.min(Remaining { total: shared, done }.left());
        let from = Twice(done).total();
        let place = |base: Va| Va::new(Offset { base: base.get(), offset: from }.address());
        let pair = match read_pair(&mut guest, place(one.at), place(two.at), count) {
            Ok(pair) => pair,
            Err(Halt::Fault(_)) if step > 1 => {
                step = 1;
                continue;
            }
            Err(halt) => return Err(halt),
        };
        match order(&pair.0, &pair.1, fold.0 == 1) {
            Ordering::Equal => done = Offset { base: done, offset: count }.address(),
            other @ (Ordering::Less | Ordering::Greater) => return Ok(Answer::new(cstr(other))),
        }
    }
    Ok(Answer::new(cstr(one.count.cmp(&two.count))))
}

/// 番地 `one` と `two` の `count` 単位ずつ (一つ目を先に読む)。
fn read_pair(guest: &mut Guest<'_>, one: Va, two: Va, count: u32) -> Result<(Vec<u16>, Vec<u16>), Halt> {
    let bytes = usize::try_from(Twice(count).total()).map_err(|_| Halt::Refused(Kernel32Case::TextTooLong.into()))?;
    let one = guest.read_vec(one, bytes)?;
    let two = guest.read_vec(two, bytes)?;
    Ok((units(&one), units(&two)))
}

/// 小さい端のバイトの対の並び `bytes` の単位 (余りの 1 バイトは捨てる)。
fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
}
