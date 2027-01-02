//! 名前の付いた鍵の関数。答えは [`sake_cng_core::ncrypt::named`]。

use sake_cng_core::ncrypt::named::NotWalking;
use sake_cng_core::Placed;
use sake_cng_core::ncrypt::Opening;
use sake_cng_core::ncrypt::named::{Lookup, NO_MORE_ITEMS, Walking, walk_refusal};
use sake_cng_core::storage::{INVALID_PARAMETER, SUCCESS};
use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::Flags;
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{NcryptCase, ObjectHandle, View, give_handle, refused, on_named, refused_provider};
use crate::cng_guest::{Cng, pointers};

#[cfg(test)]
mod tests;

/// `NCryptOpenKey(提供者, 鍵の出力先, 鍵の名前, 旧い鍵の種類, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、[`sake_cng_core::ncrypt::NcryptKeys::open`] の拒むもの、読めない名前、書けない出力先は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、他は open の答えで、成功ならだけ鍵を書く @test(sake::guests ncryptname::the_default_host_matches_windows)
/// - 失敗: 鍵を置いた後で書けずに止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn open_key(mut view: View<'_>, (ObjectHandle(provider), out, name, Flags(spec), Flags(flags)): (ObjectHandle, HandleOut, Va, Flags, Flags)) -> Result<Answer, Halt> {
    on_named(&mut view, (provider, out, name), |mut cng, state, name| {
        let key = match state.keys.open(Lookup { name: name.as_deref(), spec, flags }).ok_or_else(|| refused(NcryptCase::UnmeasuredOpen))? {
            Ok(key) => key,
            Err(status) => return Ok(Answer::new(status)),
        };
        state.keys.opened_by(Opening { key, provider });
        give_handle(&mut cng.guest, out, key)?;
        Ok(Answer::new(SUCCESS))
    })
}

/// ヒープを待つ所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Walked {
    /// 一覧の状態の番地を待つ。
    State {
        /// 一覧の旗。
        flags: u32,
        /// 鍵の名前の出力先。
        out: WordOut,
        /// 状態の出力先。
        state: WordOut,
    },
    /// 次の鍵の名前を置く番地を待つ。
    Name {
        /// 一覧の状態の番地。
        walking: u32,
        /// 鍵の名前の出力先。
        out: WordOut,
    },
}

/// ヒープを頼む一歩。
type Flow = Step<Heap, Walked>;

/// `out` に NULL を書いて `status`。
fn empty(cng: &mut Cng<'_>, out: WordOut, status: u32) -> Result<Flow, Halt> {
    cng.write(out.at(), &out.encoded(0))?;
    Ok(Step::Done(Answer::new(status)))
}

/// 一覧 `walking` の次の鍵の名前を置くヒープを頼む。終わりは `out` に NULL を書く。
fn next(view: View<'_>, walking: u32, out: WordOut) -> Result<Flow, Halt> {
    let found = view.state.keys.next_name(walking).map_err(|NotWalking| refused(NcryptCase::UnknownWalk))?;
    let Some(found) = found else {
        view.state.keys.walk(walking).map_err(|NotWalking| refused(NcryptCase::UnknownWalk))?;
        return empty(&mut Cng::new(view.guest, NcryptCase::UnwritableOutput.into()), out, NO_MORE_ITEMS);
    };
    let exhausted = || refused(NcryptCase::HeapExhausted);
    let size = found.block(Placed { base: 0, pointers: pointers(out.width()) }).and_then(|bytes| u32::try_from(bytes.len()).ok()).ok_or_else(exhausted)?;
    Ok(Step::Ask(Heap::Take(size), Walked::Name { walking, out }))
}

/// `NCryptEnumKeys(提供者, 範囲, 鍵の名前の出力先, 状態の出力先, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、渡していない状態の番地、尽きたヒープ、読み書きできない番地は `Refused`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、受けない旗と範囲は出力先を NULL にして [`walk_refusal`]。
///   他は次の鍵の `NCryptKeyName` を確保して書き、終わりは NULL を書いて NTE_NO_MORE_ITEMS @test(sake::guests ncryptname::the_default_host_matches_windows)
/// - 失敗: 一覧を進めた後で書けずに止まる
pub struct EnumKeys;

impl Operation for EnumKeys {
    type Args = (ObjectHandle, Va, WordOut, WordOut, Flags);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Walked;

    fn start(mut view: View<'_>, (ObjectHandle(provider), scope, out, state_out, Flags(flags)): Self::Args) -> Result<Flow, Halt> {
        let (mut cng, state) = view.parts(NcryptCase::UnwritableOutput);
        if let Some(answer) = refused_provider(state, provider)? {
            return Ok(Step::Done(answer));
        }
        if out.at().get() == 0 || state_out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID_PARAMETER)));
        }
        if let Some(status) = walk_refusal(flags, scope.get() != 0) {
            return empty(&mut cng, out, status);
        }
        let walking = cng.pointer_at(state_out.at(), state_out.width())?.get();
        if walking == 0 {
            return Ok(Step::Ask(Heap::Take(4), Walked::State { flags, out, state: state_out }));
        }
        next(view, walking, out)
    }

    fn resume(mut view: View<'_>, waiting: Walked, reply: Heaped) -> Result<Flow, Halt> {
        let exhausted = || refused(NcryptCase::HeapExhausted);
        let Heaped::Block(Some(block)) = reply else { return Err(exhausted()) };
        match waiting {
            Walked::State { flags, out, state: state_out } => {
                let (mut cng, state) = view.parts(NcryptCase::UnwritableOutput);
                state.keys.start_walk(Walking { state: block, flags });
                cng.write(state_out.at(), &state_out.encoded(block))?;
                next(view, block, out)
            }
            Walked::Name { walking, out } => {
                let (mut cng, state) = view.parts(NcryptCase::UnwritableOutput);
                let found = state.keys.walk(walking).ok().flatten().ok_or_else(|| refused(NcryptCase::UnknownWalk))?;
                let bytes = found.block(Placed { base: block, pointers: pointers(out.width()) }).ok_or_else(exhausted)?;
                cng.write(Va::new(block), &bytes)?;
                cng.write(out.at(), &out.encoded(block))?;
                Ok(Step::Done(Answer::new(SUCCESS)))
            }
        }
    }
}
