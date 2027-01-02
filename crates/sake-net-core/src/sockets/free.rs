//! `freeaddrinfo`。`getaddrinfo` の並べた答えのブロックを、先頭から順に返す。Windows 実機 (guest/winaddr.golden) で測った。

use sake_winapi::alloc::Release;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_save::Save;
use sake_winapi::portable::AddrInfoAt;
use sake_winapi::word::Word;

use crate::cases::Ws2_32Case;

/// 幅 `width` の ADDRINFOA の `ai_next` の位置。
const fn next_at(width: Word) -> u32 {
    if width.is_wide() { 40 } else { 28 }
}

/// 次に返すブロックと、呼んだプログラムの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Freeing {
    next: u32,
    width: Word,
}

impl Freeing {
    /// 32 ビットのプログラムの、次に返すブロック `next`。
    #[cfg(test)]
    pub(crate) const fn narrow(next: u32) -> Self {
        Self { next, width: Word::Narrow }
    }
}

/// 扱わない番地。
fn bad() -> Halt {
    Halt::Refused(Ws2_32Case::ResolveBadPointer.into())
}

/// ブロック `at` の次を読んでから `at` を返す頼み。
fn release(guest: &mut Guest<'_>, at: u32, width: Word) -> Result<Step<Release, Freeing>, Halt> {
    if at == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let next = refuse_fault(guest.read::<4>(Va::new(at.wrapping_add(next_at(width)))), Ws2_32Case::ResolveBadPointer)?;
    Ok(Step::Ask(Release { block: at }, Freeing { next: u32::from_le_bytes(next), width }))
}

/// `freeaddrinfo(答え)`。最後のエラーは変えない。
pub struct FreeAddrInfo;

impl Operation for FreeAddrInfo {
    type Args = (AddrInfoAt,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = Freeing;

    fn start(mut guest: Guest<'_>, (found,): (AddrInfoAt,)) -> Result<Step<Release, Freeing>, Halt> {
        release(&mut guest, found.at().get(), found.width())
    }

    fn resume(mut guest: Guest<'_>, Freeing { next, width }: Freeing, freed: bool) -> Result<Step<Release, Freeing>, Halt> {
        if !freed {
            return Err(bad());
        }
        release(&mut guest, next, width)
    }
}
