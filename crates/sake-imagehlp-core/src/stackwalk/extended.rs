//! `StackWalkEx`: `StackWalk64` と同じ辿り方に、STACKFRAME_EX の後ろの欄を足したもの。
//!
//! StackFrameSize は読まず書かない。InlineFrameContext は進んだ呼び出しでだけ書き、下の 2 バイトが枠の番号と種類、上の
//! 2 バイトが dbghelp の付けるプロセスごとの 0 でない値 (guest/stackex.golden)。

use core::marker::PhantomData;

use sake_winapi::args::{Flags, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Halt, Operation, Step};

use super::{Args, Form, Host, Pending, Walking, begin, resumed};

/// InlineFrameContext の欄の位置。
const INLINE: u32 = 268;
/// 上の 2 バイト。sake は一つのプロセスを動かすので一つの値。
const SIGNATURE: u32 = 0x5A4B_0000;
/// STACK_FRAME_TYPE_STACK、その RA 付き、IGNORE。
const STACK: u32 = 0x0100;
const RETURNED: u32 = 0x8100;
const IGNORE: u32 = 0xFF00;

/// `StackWalkEx` の引数。最後はフラグ。
type ExArgs = (Flags, Handle, Handle, Va, Va, Va, Va, Va, Va, Flags);

/// 進んだ呼び出しが InlineFrameContext に書く値。`walked` は前の呼び出しが書いたフレームか、`given` は渡された値。
///
/// 初めのフレームは、渡した値が 0 なら STACK、ほかは IGNORE。続きは戻り番地の付いた STACK。
#[must_use]
pub const fn inline_context(walked: bool, given: u32) -> u32 {
    let kind = match (walked, given) {
        (true, _) => RETURNED,
        (false, 0) => STACK,
        (false, _) => IGNORE,
    };
    SIGNATURE | kind
}

/// 進んだ (`moved`) なら欄を書き換える。
pub(super) fn write_inline(guest: &mut Guest<'_>, frame: Va, walked: bool, moved: bool) -> Result<(), Halt> {
    if !moved {
        return Ok(());
    }
    let at = frame.wrapping_add(INLINE);
    let [given] = guest.words(at)?;
    guest.write_words(at, &[inline_context(walked, given)])
}

/// `StackWalkEx(機械, プロセス, スレッド, STACKFRAME_EX, CONTEXT, 読み取り, 関数の表, 基底, 番地の変換, フラグ)`。
pub struct StackWalkEx<H>(PhantomData<H>);

impl<H: Host> Operation for StackWalkEx<H> {
    type Args = ExArgs;
    type State<'a> = Walking<'a, H::Images<'a>>;
    type Ask = Invoke;
    type Next = Pending;

    /// # 契約
    /// - 拒む: `StackWalk64` と同じ
    /// - 後: `StackWalk64` と同じフレームを書き、進んだら InlineFrameContext も書く @test(the_inline_context_follows_windows) @test(sake::guests stackex::the_default_host_matches_windows)
    fn start(state: Self::State<'_>, (machine, process, thread, frame, context, read, table, base, translate, _): ExArgs) -> Result<Step<Invoke, Pending>, Halt> {
        let args: Args = (machine, process, thread, frame, context, read, table, base, translate);
        begin(state, Form::Extended, args)
    }

    fn resume(mut state: Self::State<'_>, mut next: Pending, reply: Returned) -> Result<Step<Invoke, Pending>, Halt> {
        next.callbacks.answered(&mut state.guest, next.asked, &reply)?;
        resumed(state, next)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::inline_context;

    proptest! {
        /// 実機の記録の表と比べる。
        #[test]
        fn the_inline_context_follows_windows(walked in any::<bool>(), given in prop_oneof![Just(0), Just(1), Just(0x100), Just(u32::MAX), any::<u32>()]) {
            let kind = inline_context(walked, given) & 0xFFFF;
            let recorded = if walked { 0x8100 } else if given == 0 { 0x0100 } else { 0xFF00 };
            prop_assert_eq!(kind, recorded);
            prop_assert_ne!(inline_context(walked, given) >> 16, 0);
        }
    }
}
