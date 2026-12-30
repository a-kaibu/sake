//! `freeaddrinfo`。`getaddrinfo` の並べた答えのブロックを、先頭から順に返す。Windows 実機 (guest/winaddr.golden) で測った。

use sake_winapi::alloc::Release;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use crate::cases::Ws2_32Case;

/// ADDRINFOA の `ai_next` の位置。
const NEXT: u32 = 28;

/// 扱わない番地。
fn bad() -> Halt {
    Halt::Refused(Ws2_32Case::ResolveBadPointer.into())
}

/// ブロック `at` の次を読んでから `at` を返す頼み。
fn release(guest: &mut Guest<'_>, at: u32) -> Result<Step<Release, u32>, Halt> {
    if at == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let next = refuse_fault(guest.read::<4>(Va::new(at.wrapping_add(NEXT))), Ws2_32Case::ResolveBadPointer)?;
    Ok(Step::Ask(Release { block: at }, u32::from_le_bytes(next)))
}

/// `freeaddrinfo(答え)`。最後のエラーは変えない。
pub struct FreeAddrInfo;

impl Operation for FreeAddrInfo {
    type Args = (Va,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = u32;

    fn start(mut guest: Guest<'_>, (found,): (Va,)) -> Result<Step<Release, u32>, Halt> {
        release(&mut guest, found.get())
    }

    fn resume(mut guest: Guest<'_>, next: u32, freed: bool) -> Result<Step<Release, u32>, Halt> {
        if !freed {
            return Err(bad());
        }
        release(&mut guest, next)
    }
}
