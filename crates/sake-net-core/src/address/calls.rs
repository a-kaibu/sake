//! ws2_32 の住所と番号の関数 (`WSASetLastError`・`htonl`・`htons`・`ntohl`・`ntohs`・`inet_addr`・`inet_ntoa`)。
//!
//! Windows 実機 (guest/netaddr.golden) で測った。

#[cfg(test)]
pub(crate) mod tests;
pub mod presentation;

use kome::ThreadId;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{ErrorCode, HostLong, HostShort, InAddr};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, KeepError, Operation, Step, refuse_fault};

use super::{dotted, parsed, swapped_short};
use crate::cases::Ws2_32Case;

/// inet_addr が読めない住所に答える値。
const INADDR_NONE: u32 = u32::MAX;
/// inet_addr が読む住所の文字列の上限。
const TEXT_LIMIT: usize = 4096;
/// inet_ntoa の入れ物の大きさ。
const DOTTED: u32 = 16;

/// スレッドごとの inet_ntoa の入れ物 (プロセスのヒープのブロック)。スレッドの終わりに返す。
#[derive(Debug, Default, Save)]
pub struct Texts(BTreeMap<ThreadId, u32>);

impl Texts {
    /// 終わったスレッド `thread` の入れ物を、覚えから外す。
    pub fn left(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.remove(&thread)
    }
}

/// inet_ntoa の借りる状態。
pub struct Naming<'a> {
    /// スレッドごとの入れ物。
    pub texts: &'a mut Texts,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// `htonl`・`ntohl`。
///
/// # Errors
///
/// 無い。
pub const fn swap_long((): (), (value,): (HostLong,)) -> Result<Answer, Halt> {
    Ok(Answer::new(value.0.swap_bytes()))
}

/// `htons`・`ntohs`。
///
/// # Errors
///
/// 無い。
pub const fn swap_short((): (), (value,): (HostShort,)) -> Result<Answer, Halt> {
    Ok(Answer::new(swapped_short(value.0)))
}

/// `inet_addr`。住所の文字列を読み、下位のバイトが最初の部品の値にして返す。
///
/// # Errors
///
/// 読めない文字列か、長すぎる文字列は扱わない。
pub fn inet_addr(mut guest: Guest<'_>, (text,): (Va,)) -> Result<Answer, Halt> {
    if text.get() == 0 {
        return Ok(Answer::fail(WinError::WSA_FAULT, INADDR_NONE));
    }
    let text = refuse_fault(guest.c_string(text, TEXT_LIMIT), Ws2_32Case::UnreadableAddressText)?;
    let text = text.ok_or(Halt::Refused(Ws2_32Case::LongAddressText.into()))?;
    Ok(Answer::new(parsed(&text).map(u32::swap_bytes).absent(Absent::Windows("netaddr"), INADDR_NONE)))
}

/// `WSASetLastError(number)`。
pub struct SetLastError;

impl Operation for SetLastError {
    type Args = (ErrorCode,);
    type State<'a> = ();
    type Ask = KeepError;
    type Next = ();

    fn start((): (), (number,): (ErrorCode,)) -> Result<Step<KeepError, ()>, Halt> {
        Ok(Step::Ask(KeepError(number.0), ()))
    }

    fn resume((): (), (): (), (): ()) -> Result<Step<KeepError, ()>, Halt> {
        Ok(Step::Done(Answer::new(0)))
    }
}

/// `inet_ntoa(address)`。
pub struct Ntoa;

/// 入れ物 `place` へ住所を書き、最後のエラーを 0 にして番地を返す。
fn written(state: &mut Naming<'_>, place: u32, address: u32) -> Result<Step<Allocate, u32>, Halt> {
    refuse_fault(state.guest.write(Va::new(place), &dotted(address)), Ws2_32Case::TextBufferFreed)?;
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, place)))
}

impl Operation for Ntoa {
    type Args = (InAddr,);
    type State<'a> = Naming<'a>;
    type Ask = Allocate;
    type Next = u32;

    fn start(mut state: Naming<'_>, (address,): (InAddr,)) -> Result<Step<Allocate, u32>, Halt> {
        match state.texts.0.get(&state.thread).copied() {
            Some(place) => written(&mut state, place, address.0),
            None => Ok(Step::Ask(Allocate(vec![DOTTED]), address.0)),
        }
    }

    fn resume(mut state: Naming<'_>, address: u32, blocks: Option<Vec<u32>>) -> Result<Step<Allocate, u32>, Halt> {
        let place = blocks.and_then(|blocks| blocks.first().copied()).ok_or(Halt::Refused(Ws2_32Case::HeapExhausted.into()))?;
        state.texts.0.insert(state.thread, place);
        written(&mut state, place, address)
    }
}
