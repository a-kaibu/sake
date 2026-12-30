//! 表示の装置の列挙: `DirectDrawEnumerateA`・`W`・`ExA`・`ExW`。
//!
//! Windows 実機 (guest/ddenumex.golden): 最初の装置 (GUID もモニターも NULL) を必ず渡し、
//! DDENUM_ATTACHEDSECONDARYDEVICES があって続ける答えなら、デスクトップに付いたモニターごとの装置を GUID とモニターつきで渡す。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::args::{Flags, Param};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

/// DD_OK。
pub const DD_OK: u32 = 0;
/// DDERR_INVALIDPARAMS (E_INVALIDARG)。
pub const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
/// DDERR_UNSUPPORTED (E_NOTIMPL)。
pub const DDERR_UNSUPPORTED: u32 = 0x8000_4001;

/// DDENUM_ATTACHEDSECONDARYDEVICES。
const ATTACHED: u32 = 1;
/// DDENUM_ATTACHEDSECONDARYDEVICES・DDENUM_DETACHEDSECONDARYDEVICES・DDENUM_NONDISPLAYDEVICES。
const KNOWN: u32 = 7;

/// モニターに付いた装置の GUID ({67685559-3106-11D0-B971-00AA00342F9F}。guest/ddenumex.golden の guid)。
pub const ATTACHED_GUID: [u8; 16] = [0x59, 0x55, 0x68, 0x67, 0x06, 0x31, 0xD0, 0x11, 0xB9, 0x71, 0x00, 0xAA, 0x00, 0x34, 0x2F, 0x9F];
/// モニターに付いた装置の説明 (参照機。IDirectDraw7::GetDeviceIdentifier の説明と同じ)。
const ATTACHED_DESCRIPTION: &[u8] = b"NVIDIA GeForce RTX 2080 Ti\0";
/// モニターに付いた装置の名前。
const ATTACHED_NAME: &[u8] = b"\\\\.\\DISPLAY1\0";

/// 最初の表示の装置の説明 (Windows 実機 guest/ddenuma.golden・ddenuma.ja-golden。日本語は CP932 の「プライマリ ディスプレイ ドライバー」)。
const PRIMARY_ENGLISH: &[u8] = b"Primary Display Driver\0";
const PRIMARY_JAPANESE: &[u8] = b"\x83\x76\x83\x89\x83\x43\x83\x7d\x83\x8a \x83\x66\x83\x42\x83\x58\x83\x76\x83\x8c\x83\x43 \x83\x68\x83\x89\x83\x43\x83\x6f\x81\x5b\0";
/// 最初の表示の装置の名前。
pub const PRIMARY_NAME: &[u8] = b"display\0";

/// コードページ `page` の Windows の、最初の表示の装置の説明 (終わりの 0 を含む)。
///
/// # 契約
/// - 後: 1252 は英語、932 は日本語 @test(sake::guests ddenuma::the_default_host_matches_windows) @kani(ddraw_primary_description)
#[must_use]
pub const fn primary_description(page: CodePage) -> &'static [u8] {
    match page {
        CodePage::Western => PRIMARY_ENGLISH,
        CodePage::Japanese => PRIMARY_JAPANESE,
    }
}

/// 旗 `flags` の列挙が、最初の装置の後にモニターに付いた装置を渡すか。
///
/// # 契約
/// - 拒む: 知らない旗があれば `None`
/// - 後: DDENUM_ATTACHEDSECONDARYDEVICES があれば真。切り離した装置と表示でない装置は参照機に無い @kani(ddraw_enumerate_flags) @test(sake::guests ddenumex::the_default_host_matches_windows)
#[must_use]
pub const fn lists_attached(flags: u32) -> Option<bool> {
    if flags & !KNOWN != 0 {
        return None;
    }
    Some(flags & ATTACHED != 0)
}

/// 装置の GUID `guid` が、参照機の一つの装置を指すか。
///
/// # 契約
/// - 後: 全て 0 (最初の装置) か、列挙がモニターに付いた装置に渡す GUID なら真 @kani(ddraw_two_guids_name_the_display)
#[must_use]
pub const fn names_display(guid: &[u8; 16]) -> bool {
    let guid = u128::from_le_bytes(*guid);
    guid == 0 || guid == u128::from_le_bytes(ATTACHED_GUID)
}

/// 列挙が借りるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// プロセスの ANSI のコードページ (最初の装置の説明の言語)。
    pub page: CodePage,
    /// 主のモニターのハンドル。
    pub monitor: u32,
}

/// 一つの装置を呼び返しに渡す引数。最初の装置の GUID は NULL。
fn offer(callback: Va, guid: Argument, description: &[u8], name: &[u8], rest: &[u32]) -> Invoke {
    let mut args = vec![guid, Argument::Block(description.to_vec()), Argument::Block(name.to_vec())];
    args.extend(rest.iter().map(|value| Argument::Value(*value)));
    Invoke { target: callback.get(), args }
}

/// `DirectDrawEnumerateA(lpCallback, lpContext)`: 最初の表示の装置だけを呼び返しに渡す。
pub struct EnumerateA;

impl Operation for EnumerateA {
    type Args = (Va, Param);
    type State<'a> = Listing;
    type Ask = Invoke;
    type Next = ();

    fn start(listing: Listing, (callback, context): Self::Args) -> Result<Step<Invoke, ()>, Halt> {
        if callback.get() == 0 {
            return Ok(Step::Done(Answer::new(DDERR_INVALIDPARAMS)));
        }
        let call = offer(callback, Argument::Value(0), primary_description(listing.page), PRIMARY_NAME, &[context.0]);
        Ok(Step::Ask(call, ()))
    }

    /// 呼び返しの答えに関わらず DD_OK。
    fn resume(_: Listing, (): (), _: Returned) -> Result<Step<Invoke, ()>, Halt> {
        Ok(Step::Done(Answer::new(DD_OK)))
    }
}

/// モニターに付いた装置をまだ渡していない列挙。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Attached {
    /// 呼び返し。
    callback: u32,
    /// 呼び返しに渡す値。
    context: u32,
}

/// `DirectDrawEnumerateExA(lpCallback, lpContext, dwFlags)`。
pub struct EnumerateExA;

impl Operation for EnumerateExA {
    type Args = (Va, Param, Flags);
    type State<'a> = Listing;
    type Ask = Invoke;
    type Next = Option<Attached>;

    fn start(listing: Listing, (callback, context, flags): Self::Args) -> Result<Step<Invoke, Self::Next>, Halt> {
        let (Some(attached), true) = (lists_attached(flags.0), callback.get() != 0) else {
            return Ok(Step::Done(Answer::new(DDERR_INVALIDPARAMS)));
        };
        let call = offer(callback, Argument::Value(0), primary_description(listing.page), PRIMARY_NAME, &[context.0, 0]);
        Ok(Step::Ask(call, attached.then_some(Attached { callback: callback.get(), context: context.0 })))
    }

    /// 呼び返しが 0 を返したら、そこで終わる。
    fn resume(listing: Listing, next: Self::Next, returned: Returned) -> Result<Step<Invoke, Self::Next>, Halt> {
        let Some(Attached { callback, context }) = next.filter(|_| returned.value != 0) else {
            return Ok(Step::Done(Answer::new(DD_OK)));
        };
        let guid = Argument::Block(ATTACHED_GUID.to_vec());
        let call = offer(Va::new(callback), guid, ATTACHED_DESCRIPTION, ATTACHED_NAME, &[context, listing.monitor]);
        Ok(Step::Ask(call, None))
    }
}

/// `DirectDrawEnumerateW(lpCallback, lpContext)`。呼び返しを呼ばず、呼び返しが NULL なら DDERR_INVALIDPARAMS、
/// ほかは DDERR_UNSUPPORTED (guest/ddcom.golden)。
///
/// # Errors
///
/// 無い (表の行の形に合わせる)。
///
/// # 契約
/// - 後: NULL の呼び返しだけが DDERR_INVALIDPARAMS @test(wide_enumerations_call_nothing)
pub const fn enumerate_w(_: Listing, (callback, _context): (Va, Va)) -> Result<Answer, Halt> {
    Ok(Answer::new(if callback.get() == 0 { DDERR_INVALIDPARAMS } else { DDERR_UNSUPPORTED }))
}

/// `DirectDrawEnumerateExW(lpCallback, lpContext, dwFlags)`。引数に関わらず DDERR_UNSUPPORTED (guest/ddcom.golden)。
///
/// # Errors
///
/// 無い (表の行の形に合わせる)。
pub const fn enumerate_ex_w(_: Listing, (_callback, _context, _flags): (Va, Va, Flags)) -> Result<Answer, Halt> {
    Ok(Answer::new(DDERR_UNSUPPORTED))
}
