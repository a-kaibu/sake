//! プロセスのヒープに並びを作る関数と、それを返す `NCryptFreeBuffer`。

use sake_cng_core::Placed;
use sake_cng_core::storage::{self, Enumeration, INVALID_PARAMETER, SUCCESS};
use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::Flags;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{NcryptCase, ObjectHandle, View, refused, refused_provider};
use crate::cng_guest::{Cng, pointers};

#[cfg(test)]
mod tests;

/// ヒープに作る並びの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Rows {
    /// アルゴリズムの並び (操作と旗)。
    Algorithms {
        /// 操作。
        operations: u32,
        /// 旗。
        flags: u32,
    },
    /// 提供者の並び。
    Providers,
}

impl Rows {
    /// 番地 `base` に置く並びと、行の数。
    fn placed(self, base: u32, out: WordOut) -> Option<(Vec<u8>, usize)> {
        let pointers = pointers(out.width());
        match self {
            Rows::Algorithms { operations, flags } => {
                let rows = storage::listed(Enumeration { operations, flags }).ok()?;
                Some((storage::listing(&rows, Placed { base, pointers })?, rows.len()))
            }
            Rows::Providers => Some((storage::provider_listing(Placed { base, pointers })?, storage::PROVIDERS.len())),
        }
    }
}

/// 並びを置くヒープの番地を待つ所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Publishing {
    rows: Rows,
    /// 数の出力先。
    count: Va,
    /// 並びの出力先。
    list: WordOut,
}

/// ヒープを頼む一歩。
type Flow = Step<Heap, Publishing>;

/// 並び `publishing` の大きさのヒープを頼む。
fn ask(publishing: Publishing) -> Result<Flow, Halt> {
    let size = publishing.rows.placed(0, publishing.list).and_then(|(bytes, _)| u32::try_from(bytes.len()).ok()).ok_or_else(|| refused(NcryptCase::HeapExhausted))?;
    Ok(Step::Ask(Heap::Take(size), publishing))
}

/// ヒープの番地に並びを置き、数と番地を書いて SUCCESS。
fn publish(view: View<'_>, publishing: Publishing, reply: Heaped) -> Result<Flow, Halt> {
    let exhausted = || refused(NcryptCase::HeapExhausted);
    let Heaped::Block(Some(block)) = reply else { return Err(exhausted()) };
    let (bytes, rows) = publishing.rows.placed(block, publishing.list).ok_or_else(exhausted)?;
    let mut cng = Cng::new(view.guest, NcryptCase::UnwritableOutput.into());
    cng.write(Va::new(block), &bytes)?;
    cng.write(publishing.count, &u32::try_from(rows).map_err(|_| exhausted())?.to_le_bytes())?;
    cng.write(publishing.list.at(), &publishing.list.encoded(block))?;
    Ok(Step::Done(Answer::new(SUCCESS)))
}

/// `NCryptEnumAlgorithms(提供者, 操作, 数の出力先, 並びの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない NULL でない提供者、尽きたヒープ、書けない出力先は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER (どちらも何も書かない)。[`storage::listed`] の失敗は
///   数と並びに 0 を書き、成功はヒープに並びを作って書く @test(sake::guests ncrypt::the_default_host_matches_windows)
/// - 失敗: 並びを確保した後で書けずに止まる
pub struct EnumAlgorithms;

impl Operation for EnumAlgorithms {
    type Args = (ObjectHandle, Flags, Va, WordOut, Flags);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Publishing;

    fn start(view: View<'_>, (ObjectHandle(provider), Flags(operations), count, list, Flags(flags)): Self::Args) -> Result<Flow, Halt> {
        if let Some(answer) = refused_provider(view.state, provider)? {
            return Ok(Step::Done(answer));
        }
        if count.get() == 0 || list.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID_PARAMETER)));
        }
        if let Err(status) = storage::listed(Enumeration { operations, flags }) {
            let mut cng = Cng::new(view.guest, NcryptCase::UnwritableOutput.into());
            cng.write(count, &0_u32.to_le_bytes())?;
            cng.write(list.at(), &list.encoded(0))?;
            return Ok(Step::Done(Answer::new(status)));
        }
        ask(Publishing { rows: Rows::Algorithms { operations, flags }, count, list })
    }

    fn resume(view: View<'_>, next: Publishing, reply: Heaped) -> Result<Flow, Halt> {
        publish(view, next, reply)
    }
}

/// `NCryptEnumStorageProviders(数の出力先, 並びの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 尽きたヒープ、書けない出力先は `Refused`
/// - 後: 受けない旗は NTE_BAD_FLAGS、NULL の出力先は INVALID_PARAMETER (どちらも何も書かない)。成功はヒープに並びを作り数と番地を書く
///   @test(sake::guests ncryptprop::the_default_host_matches_windows)
/// - 失敗: 並びを確保した後で書けずに止まる
pub struct EnumStorageProviders;

impl Operation for EnumStorageProviders {
    type Args = (Va, WordOut, Flags);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Publishing;

    fn start(_: View<'_>, (count, list, Flags(flags)): Self::Args) -> Result<Flow, Halt> {
        if !storage::flags_accepted(flags) {
            return Ok(Step::Done(Answer::new(storage::BAD_FLAGS)));
        }
        if count.get() == 0 || list.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID_PARAMETER)));
        }
        ask(Publishing { rows: Rows::Providers, count, list })
    }

    fn resume(view: View<'_>, next: Publishing, reply: Heaped) -> Result<Flow, Halt> {
        publish(view, next, reply)
    }
}

/// ヒープへ返した番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Returning;

/// `NCryptFreeBuffer(番地)`。
///
/// # 契約
/// - 拒む: ヒープで確保していない番地は `Refused`
/// - 後: NULL は何もせず、他はヒープへ返す。答えは SUCCESS @test(sake::guests ncrypt::the_default_host_matches_windows)
pub struct FreeBuffer;

impl Operation for FreeBuffer {
    type Args = (Va,);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Returning;

    fn start(view: View<'_>, (at,): Self::Args) -> Result<Step<Heap, Returning>, Halt> {
        view.state.keys.end_walk(at.get());
        Ok(if at.get() == 0 { Step::Done(Answer::new(SUCCESS)) } else { Step::Ask(Heap::Free(at.get()), Returning) })
    }

    fn resume(_: View<'_>, Returning: Returning, reply: Heaped) -> Result<Step<Heap, Returning>, Halt> {
        if reply != Heaped::Freed(true) {
            return Err(refused(NcryptCase::UnknownBuffer));
        }
        Ok(Step::Done(Answer::new(SUCCESS)))
    }
}
