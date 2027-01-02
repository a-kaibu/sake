//! `inet_pton`・`InetPtonW`・`inet_ntop`・`InetNtopW`。読み書きは [`crate::address::presentation`]。
//!
//! Windows 実機 (guest/inetpton.golden) で測った。

use sake_winapi::args::Number;
use sake_winapi::portable::SizeT;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::address::presentation::{Binary, four, six, written};
use crate::cases::Ws2_32Case;

const AF_INET: u32 = 2;
const AF_INET6: u32 = 23;
/// 読む文字列の上限。住所の文字列はこれより短い。
const TEXT_LIMIT: usize = 128;
/// inet_pton の失敗の答え (-1)。
const FAILED: u32 = u32::MAX;

/// 文字列の単位の幅。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Chars {
    Narrow,
    Wide,
}

fn pton(mut guest: Guest<'_>, chars: Chars, (family, text, out): (Number, Va, Va)) -> Result<Answer, Halt> {
    if family.0 != AF_INET && family.0 != AF_INET6 {
        return Ok(Answer::fail(WinError::WSA_FAMILY_NOT_SUPPORTED, FAILED));
    }
    if text.get() == 0 || out.get() == 0 {
        return Ok(Answer::fail(WinError::WSA_FAULT, FAILED));
    }
    let units = match chars {
        Chars::Wide => refuse_fault(guest.wide_string(text, TEXT_LIMIT), Ws2_32Case::UnreadableAddressText)?,
        Chars::Narrow => refuse_fault(guest.c_string(text, TEXT_LIMIT), Ws2_32Case::UnreadableAddressText)?.map(|bytes| bytes.into_iter().map(u16::from).collect()),
    };
    // 上限を超える長さの文字列は、住所ではない。
    let Some(units) = units else { return Ok(Answer::new(0)) };
    let read = if family.0 == AF_INET { four(&units) } else { six(&units) };
    // 読めない文字列でも、読めた所までは書く。
    if !read.written.is_empty() {
        refuse_fault(guest.write(out, &read.written), Ws2_32Case::TextBufferFreed)?;
    }
    if !read.whole {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(1))
}

/// 住所 `address` の指す族の 4 バイトか 16 バイトを読む。
fn binary(guest: &mut Guest<'_>, family: u32, address: Va) -> Result<Binary, Halt> {
    let read = if family == AF_INET {
        guest.read::<4>(address).map(Binary::Four)
    } else {
        guest.read::<16>(address).map(Binary::Six)
    };
    refuse_fault(read, Ws2_32Case::UnreadableAddressText)
}

fn ntop(mut guest: Guest<'_>, chars: Chars, (family, address, out, size): (Number, Va, Va, SizeT)) -> Result<Answer, Halt> {
    if family.0 != AF_INET && family.0 != AF_INET6 {
        return Ok(Answer::fail(WinError::WSA_FAMILY_NOT_SUPPORTED, 0));
    }
    if address.get() == 0 || out.get() == 0 {
        return Ok(Answer::fail(WinError::WSA_INVALID, 0));
    }
    let text = written(binary(&mut guest, family.0, address)?);
    let units = text.len().saturating_add(1);
    if size.0 < u64::try_from(units).map_err(|_| Halt::Refused(Ws2_32Case::LongAddressText.into()))? {
        return Ok(Answer::fail(WinError::WSA_INVALID, 0));
    }
    let mut bytes = Vec::with_capacity(units.saturating_mul(2));
    for unit in text.bytes().chain([0]) {
        bytes.push(unit);
        if chars == Chars::Wide {
            bytes.push(0);
        }
    }
    refuse_fault(guest.write(out, &bytes), Ws2_32Case::TextBufferFreed)?;
    Ok(Answer::new(out.get()))
}

/// `inet_pton(family, text, out)`。
///
/// # Errors
///
/// 読めない文字列か書けない出力は扱わない。
pub fn inet_pton(guest: Guest<'_>, args: (Number, Va, Va)) -> Result<Answer, Halt> {
    pton(guest, Chars::Narrow, args)
}

/// `InetPtonW(family, text, out)`。
///
/// # Errors
///
/// [`inet_pton`] と同じ。
pub fn inet_pton_w(guest: Guest<'_>, args: (Number, Va, Va)) -> Result<Answer, Halt> {
    pton(guest, Chars::Wide, args)
}

/// `inet_ntop(family, address, out, size)`。`size` は文字の数。
///
/// # Errors
///
/// 読めない住所か書けない出力は扱わない。
pub fn inet_ntop(guest: Guest<'_>, args: (Number, Va, Va, SizeT)) -> Result<Answer, Halt> {
    ntop(guest, Chars::Narrow, args)
}

/// `InetNtopW(family, address, out, size)`。`size` は文字の数。
///
/// # Errors
///
/// [`inet_ntop`] と同じ。
pub fn inet_ntop_w(guest: Guest<'_>, args: (Number, Va, Va, SizeT)) -> Result<Answer, Halt> {
    ntop(guest, Chars::Wide, args)
}
