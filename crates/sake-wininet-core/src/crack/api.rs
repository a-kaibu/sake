//! `InternetCrackUrlA`・`InternetCrackUrlW` の処理。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::UrlComponentsAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::read::{Parts, Slot, url};
use super::write::Output;
use super::{Mode, Parsed, Refusal, crack};
use crate::WininetCase;

/// ERROR_INTERNET_INVALID_URL (guest/crackurl.golden)。
const INVALID_URL: WinError = WinError::code::<12005>();
/// ERROR_INTERNET_UNRECOGNIZED_SCHEME (guest/crackurl.golden)。
const UNRECOGNIZED_SCHEME: WinError = WinError::code::<12006>();

/// 呼び出しの引数。
#[derive(Debug, Clone, Copy)]
pub(super) struct Call {
    /// URL。
    pub(super) url: Va,
    /// URL の文字の数。0 は終わりの 0 まで。
    pub(super) length: u32,
    /// `dwFlags`。
    pub(super) flags: u32,
    /// URL_COMPONENTS。
    pub(super) parts: Va,
    /// 呼んだプログラムの番地の幅。
    pub(super) width: Word,
    /// 文字列の形。
    pub(super) kind: Encoding,
}

/// ポインタを返す先の、呼んだ側の URL とは別の入れ物に要るバイトの数。フラグがあり、ポインタを求める部分がある A の呼び出しだけが
/// 使う (Windows は関数の中の写しを指す)。
///
/// # 契約
/// - 後: 上の通り @test(a_call_stays_inside_what_the_caller_gave)
pub(super) fn scratch_size(guest: &mut Guest<'_>, call: Call) -> Result<Option<u32>, Halt> {
    if call.kind == Encoding::Wide || call.url.get() == 0 || call.parts.get() == 0 {
        return Ok(None);
    }
    let Some(parts) = Parts::read(guest, call.parts, call.width)? else { return Ok(None) };
    let flagged = Mode::of(call.flags).is_some_and(|mode| mode != Mode::Plain);
    if !(flagged && parts.has(Slot::is_pointer) && parts.has(Slot::holds)) {
        return Ok(None);
    }
    let text = url(guest, call)?;
    Ok(Some(sake_num::len32(text.len().saturating_add(1)).absent(Absent::OutOfRange, u32::MAX)))
}

/// `InternetCrackUrl`。`scratch` は [`scratch_size`] が求めた入れ物。
///
/// # 契約
/// - 後: guest/crackurl.golden の通り @test(sake::guests crackurl::the_default_host_matches_windows)
pub(super) fn crack_url(mut guest: Guest<'_>, call: Call, scratch: Option<Va>) -> Result<Answer, Halt> {
    let invalid = Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    if call.url.get() == 0 || call.parts.get() == 0 {
        return invalid;
    }
    let (Some(parts), Some(mode)) = (Parts::read(&mut guest, call.parts, call.width)?, Mode::of(call.flags)) else { return invalid };
    if mode != Mode::Plain && !parts.has(Slot::holds) {
        return invalid;
    }
    let text = url(&mut guest, call)?;
    if call.kind == Encoding::Ansi {
        parts.clear(&mut guest)?;
    }
    let Parsed { work, parts: cracked } = crack(&text, mode, parts.extra_wanted(call.kind));
    if call.kind == Encoding::Ansi && mode == Mode::Plain && work != text {
        guest.write(call.url, &work)?;
    }
    let cracked = match cracked {
        Ok(cracked) => cracked,
        Err(Refusal::Invalid) => return Ok(Answer::fail(INVALID_URL, 0)),
        Err(Refusal::Unrecognized) => return Ok(Answer::fail(UNRECOGNIZED_SCHEME, 0)),
    };
    let mut base = call.url;
    if let Some(place) = scratch {
        guest.write(place, &[work.as_slice(), &[0]].concat())?;
        base = place;
    }
    let mut output = Output { parts: &parts, text: &text, work: &work, cracked: &cracked, mode, kind: call.kind, base, short: false, lossy: false };
    let written = match call.kind {
        Encoding::Ansi => output.narrow(&mut guest)?,
        Encoding::Wide => output.wide(&mut guest)?,
    };
    if !written {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    Ok(match (output.short, output.lossy) {
        (true, _) => Answer::fail(WinError::INSUFFICIENT_BUFFER, 0),
        (false, true) => Answer::fail(WinError::NO_UNICODE_TRANSLATION, 1),
        (false, false) => Answer::fail(WinError::SUCCESS, 1),
    })
}

/// ポインタを返すための、プロセスの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Scratch {
    /// 番地。
    at: Va,
    /// 大きさ。
    size: u32,
}

/// `InternetCrackUrl` の触る所。
pub trait Cracking {
    /// 呼んだプロセスのメモリとヒープ。
    fn heap(&mut self) -> &mut dyn Blocks;

    /// 取ってある入れ物。
    fn scratch(&mut self) -> &mut Option<Scratch>;
}

/// 呼んだプロセスのメモリ。
fn guest(state: &mut dyn Cracking) -> Guest<'_> {
    let heap = state.heap();
    let process = heap.process();
    Guest::new(heap, process)
}

/// `size` バイト以上の入れ物。小さければ取り直す。取れなければ扱わない。
fn hold(state: &mut dyn Cracking, size: u32) -> Result<Va, Halt> {
    let held = *state.scratch();
    match held {
        None => renew(state, size),
        Some(held) => replace(state, held, size),
    }
}

/// 取ってある `held` が `size` バイトに足りればそれ、足りなければ放して取り直したもの。
fn replace(state: &mut dyn Cracking, held: Scratch, size: u32) -> Result<Va, Halt> {
    if held.size >= size {
        return Ok(held.at);
    }
    // ゲストが前の入れ物を解放していれば、ヒープは変わらない。
    let _freed = state.heap().give(held.at.get())?;
    renew(state, size)
}

/// 新しい `size` バイトの入れ物。
fn renew(state: &mut dyn Cracking, size: u32) -> Result<Va, Halt> {
    let at = Va::new(state.heap().take(size, false)?.ok_or(Halt::Refused(WininetCase::HeapExhausted.into()))?);
    *state.scratch() = Some(Scratch { at, size });
    Ok(at)
}

/// 二つの関数の本体。A の関数がフラグと共にポインタを求めたときは、プロセスの入れ物に写しを置く。
fn cracked(state: &mut dyn Cracking, call: Call) -> Result<Answer, Halt> {
    let scratch = match scratch_size(&mut guest(state), call)? {
        Some(size) => Some(hold(state, size)?),
        None => None,
    };
    crack_url(guest(state), call, scratch)
}

/// `InternetCrackUrlA(URL, 長さ, フラグ, URL_COMPONENTS)`。
///
/// # Errors
///
/// 読み書きできない番地か、入れ物を取れないヒープ。
///
/// # 契約
/// - 後: 求めたポインタは、呼んだ側の URL かプロセスの一つの入れ物の中を指す @test(pointers_stay_in_one_scratch) @test(sake::guests crackurl::the_default_host_matches_windows)
pub fn internet_crack_url_a(state: &mut dyn Cracking, (url, length, flags, parts): (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Answer, Halt> {
    cracked(state, Call { url, length: length.0, flags: flags.0, parts: parts.at(), width: parts.width(), kind: Encoding::Ansi })
}

/// `InternetCrackUrlW`。
///
/// # Errors
///
/// 読み書きできない番地。
pub fn internet_crack_url_w(state: &mut dyn Cracking, (url, length, flags, parts): (Va, Capacity, Flags, UrlComponentsAt)) -> Result<Answer, Halt> {
    cracked(state, Call { url, length: length.0, flags: flags.0, parts: parts.at(), width: parts.width(), kind: Encoding::Wide })
}
