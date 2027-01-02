//! 文字列の比較 (kernel32 の `CompareStringA`・`CompareStringW`・`lstrcmpA` の組) と、並べ替えのキー (`LCMapStringA` の
//! `LCMAP_SORTKEY`)。並びの重みは [`crate::sortkey`] にある。

use core::cmp::Ordering;

use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Short, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::sortkey::ready::Sorting;
use crate::sortkey::{Rules, sort_key};
use crate::thread::frames::Clear;

mod locale;
pub mod mapping;
pub mod named;
mod order;
pub mod ordinal;
#[cfg(test)]
mod tests;

use locale::Collator;
use order::{order_of, wide_order};
pub use order::{Unordered, linguistic_order, page};

const LCMAP_SORTKEY: u32 = 0x400;

/// 比べる関数の触る所。
pub trait Collation {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 呼んだスレッドが `SetThreadLocale` で選んだ地域 (選んでいなければ `None`)。
    fn thread_lcid(&self) -> Option<u32>;

    /// 並べ方の表を読んだか。
    fn sorting(&mut self) -> &mut Sorting;
}

/// `CompareString` の戻り値 (`CSTR_LESS_THAN`・`CSTR_EQUAL`・`CSTR_GREATER_THAN`)。
#[must_use]
pub const fn cstr(order: Ordering) -> u32 {
    match order {
        Ordering::Less => 1,
        Ordering::Equal => 2,
        Ordering::Greater => 3,
    }
}

/// `lstrcmp` の戻り値 (-1・0・1)。
const fn signed(order: Ordering) -> u32 {
    match order {
        Ordering::Less => u32::MAX,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// プロセスで最初の比べる呼び出しなら真 (最後のエラーは `ERROR_SUCCESS` になる)。
pub fn first_compare(sorting: &mut Sorting) -> bool {
    core::mem::replace(sorting, Sorting::Ready) == Sorting::Unready
}

fn answered(state: &mut dyn Collation, value: u32) -> Answer {
    let first = first_compare(state.sorting());
    Answer { error: first.then_some(WinError::SUCCESS), ..Answer::new(value) }
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 長さの引数: -1 は終わりの 0 まで (`None`)。
fn length(value: u32) -> Result<Option<usize>, Halt> {
    match value.cast_signed() {
        -1 => Ok(None),
        count if count >= 0 => Ok(Some(sake_mem::guest::host_len(value))),
        _ => Err(refused(Kernel32Case::LengthBelowMinus1)),
    }
}

/// 読めないバイトは、Windows の答えを測っていない。
fn unreadable(halt: Halt) -> Halt {
    match halt {
        Halt::Fault(_) => refused(Kernel32Case::UnreadableString),
        other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => other,
    }
}

/// `len` バイト (-1 なら終わりの 0 の手前まで) の列。
fn bytes(mut guest: Guest<'_>, at: Va, len: u32) -> Result<Short<u8>, Halt> {
    match length(len)? {
        Some(count) => guest.short_vec(at, count).map_err(unreadable),
        None => guest.short_string(at).map_err(unreadable)?.ok_or(refused(Kernel32Case::UnreadableString)),
    }
}

/// `len` 単位 (-1 なら終わりの 0 の手前まで) の列。
fn units(mut guest: Guest<'_>, at: Va, len: u32) -> Result<Short<u16>, Halt> {
    match length(len)? {
        Some(count) => {
            let bytes = guest.short_vec(at, count.saturating_mul(2)).map_err(unreadable)?;
            Ok(bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
        }
        None => guest.short_wide_string(at).map_err(unreadable)?.ok_or(refused(Kernel32Case::UnreadableString)),
    }
}

/// 呼び出しの渡す地域の並べ方。
fn collator(locale: LocaleNumber) -> Result<Collator, Halt> {
    Collator::of(locale.0).ok_or(refused(Kernel32Case::OtherLocale))
}

/// `CompareStringA` と `CompareStringW` の引数。
type Compared = (LocaleNumber, Flags, Va, DataLength, Va, DataLength);

/// `CompareStringA`。
///
/// # Errors
/// 測っていない地域・旗・字は扱わない使い方。
pub fn compare_string_a(state: &mut dyn Collation, (locale, flags, first, first_len, second, second_len): Compared) -> Result<Answer, Halt> {
    let collator = collator(locale)?;
    let system = state.code_page();
    let rules = Rules::of(flags.0, page(system)).ok_or(refused(Kernel32Case::OtherCompareFlags))?;
    if collator == Collator::Invalid {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let first = bytes(state.guest(), first, first_len.0)?;
    let second = bytes(state.guest(), second, second_len.0)?;
    let code_page = collator.narrow(&first, &second, system).ok_or(refused(Kernel32Case::OtherLocale))?;
    let rules = Rules { code_page: page(code_page), ..rules };
    let order = order_of(&first, &second, rules).ok_or(refused(Kernel32Case::UnmeasuredSortBytes))?;
    Ok(answered(state, cstr(order)))
}

/// `CompareStringW`。
///
/// # Errors
/// 測っていない地域・字は扱わない使い方。
///
/// # 契約
/// - 後: [`linguistic_order`] の順の `CSTR_*`。NULL の列は 0 と `ERROR_INVALID_PARAMETER`、受け取らない旗は 0 と `ERROR_INVALID_FLAGS` @test(sake::guests x64text::the_default_host_matches_windows) @test(compare_string_w_follows_the_order)
pub fn compare_string_w(state: &mut dyn Collation, (locale, flags, first, first_len, second, second_len): Compared) -> Result<Answer, Halt> {
    let collator = collator(locale)?;
    compare_wide(state, collator, (flags, first, first_len, second, second_len))
}

/// 地域の並べ方 `collator` で二つの UTF-16 の列を比べる。
fn compare_wide(state: &mut dyn Collation, collator: Collator, (flags, first, first_len, second, second_len): (Flags, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    let system = state.code_page();
    let missing = first.get() == 0 || second.get() == 0;
    if Rules::linguistic(flags.0, page(system)).is_none() {
        if missing || collator == Collator::Invalid {
            return Err(refused(Kernel32Case::UnmeasuredErrorPair));
        }
        return Ok(Answer::fail(WinError::INVALID_FLAGS, 0));
    }
    if missing || collator == Collator::Invalid {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let first = units(state.guest(), first, first_len.0)?;
    let second = units(state.guest(), second, second_len.0)?;
    let code_page = collator.wide(&first, &second, system).ok_or(refused(Kernel32Case::OtherLocale))?;
    let order = linguistic_order(&first, &second, flags.0, code_page).map_err(|_| refused(Kernel32Case::UnmeasuredSortBytes))?;
    Ok(answered(state, cstr(order)))
}

fn lstrcmp(state: &mut dyn Collation, text: Encoding, ignore_case: bool, (first, second): (Va, Va)) -> Result<Answer, Halt> {
    if first.get() == 0 || second.get() == 0 {
        let order = (first.get() != 0).cmp(&(second.get() != 0));
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, signed(order)));
    }
    let unsorted = refused(Kernel32Case::ThreadLocaleSort);
    let collator = match state.thread_lcid() {
        None => Collator::Default,
        Some(lcid) => Collator::of(lcid).filter(|found| *found != Collator::Invalid).ok_or(refused(Kernel32Case::ThreadLocaleSort))?,
    };
    let system = state.code_page();
    let rules = |code_page| Rules { ignore_case, string_sort: false, numbers: false, ignore_symbols: false, code_page: page(code_page) };
    let ordered = match text {
        Encoding::Ansi => {
            let first = bytes(state.guest(), first, u32::MAX)?;
            let second = bytes(state.guest(), second, u32::MAX)?;
            order_of(&first, &second, rules(collator.narrow(&first, &second, system).ok_or(unsorted)?))
        }
        Encoding::Wide => {
            let first = units(state.guest(), first, u32::MAX)?;
            let second = units(state.guest(), second, u32::MAX)?;
            wide_order(&first, &second, rules(collator.wide(&first, &second, system).ok_or(unsorted)?))
        }
    };
    let order = ordered.ok_or(refused(Kernel32Case::UnmeasuredSortBytes))?;
    Ok(answered(state, signed(order)))
}

/// `lstrcmpA`。
///
/// # Errors
/// 測っていない地域と字は扱わない使い方。
pub fn lstrcmp_a(state: &mut dyn Collation, texts: (Va, Va)) -> Result<Answer, Halt> {
    lstrcmp(state, Encoding::Ansi, false, texts)
}

/// `lstrcmpiA`。
///
/// # Errors
/// 測っていない地域と字は扱わない使い方。
pub fn lstrcmpi_a(state: &mut dyn Collation, texts: (Va, Va)) -> Result<Answer, Halt> {
    lstrcmp(state, Encoding::Ansi, true, texts)
}

/// `lstrcmpW`。
///
/// # Errors
/// 測っていない地域と字は扱わない使い方。
pub fn lstrcmp_w(state: &mut dyn Collation, texts: (Va, Va)) -> Result<Answer, Halt> {
    lstrcmp(state, Encoding::Wide, false, texts)
}

/// `lstrcmpiW`。
///
/// # Errors
/// 測っていない地域と字は扱わない使い方。
pub fn lstrcmpi_w(state: &mut dyn Collation, texts: (Va, Va)) -> Result<Answer, Halt> {
    lstrcmp(state, Encoding::Wide, true, texts)
}

/// `LCMapStringA` の旗が並べ替えのキーを頼むか。
#[must_use]
pub const fn asks_for_key(flags: u32) -> bool {
    flags & LCMAP_SORTKEY != 0
}

/// `LCMapStringA(LCMAP_SORTKEY)`: キーを `target` に書いて、その長さを返す。
///
/// # Errors
/// 測っていない地域・旗・字と、キーの入らない書き先は扱わない使い方。
///
/// # 契約
/// - 後: 書くキーは [`sort_key`] の列で、長さは戻り値 @test(a_sort_key_is_written_whole)
pub fn sort_key_of(state: &mut dyn Collation, (locale, flags, source, source_len, target, target_len): Compared) -> Result<Answer, Halt> {
    let collator = collator(locale)?;
    if collator == Collator::Invalid {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let system = state.code_page();
    let rules = Rules::of(Clear { flags: flags.0, mask: LCMAP_SORTKEY }.apply(), page(system)).ok_or(refused(Kernel32Case::OtherMapFlags))?;
    let text = bytes(state.guest(), source, source_len.0)?;
    let code_page = collator.narrow(&text, &[], system).ok_or(refused(Kernel32Case::OtherLocale))?;
    let key = sort_key(&text, Rules { code_page: page(code_page), ..rules }).ok_or(refused(Kernel32Case::UnmeasuredSortBytes))?;
    let length = u32::try_from(key.len()).map_err(|_| Halt::Broken(sake_core::end::Broken::State("キーの長さ")))?;
    if target_len.0.cast_signed() <= 0 || length > target_len.0 {
        return Err(refused(Kernel32Case::SortKeyTargetTooSmall));
    }
    state.guest().write(target, &key)?;
    Ok(Answer::new(length))
}
