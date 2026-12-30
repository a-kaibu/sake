//! ゲストの作った源を尋ねながら向きの変換を初期化する。

use sake_image::Size;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::*;

const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 参照を返す呼び出しを順に行い、終えたら `code` を返す。
fn series(state: &mut State<'_>, mut rest: Vec<(u32, u32)>, code: u32) -> Stepped {
    if rest.is_empty() {
        return Ok(Step::Done(Answer::new(code)));
    }
    let (object, slot) = rest.remove(0);
    let call = method(&mut state.guest, object, slot, vec![Argument::Value(object)])?;
    Ok(Step::Ask(call, Rotating::Releasing { rest, code }))
}

/// 源の `slot` 番目の方法を呼ぶ。`args` は this の後の引数。
fn call(state: &mut State<'_>, object: u32, slot: u32, args: impl IntoIterator<Item = Argument>, next: Rotating) -> Stepped {
    let args = std::iter::once(Argument::Value(object)).chain(args).collect();
    Ok(Step::Ask(method(&mut state.guest, object, slot, args)?, next))
}

/// 源のインターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねずに無いと答えたのと同じに進む。
pub(super) fn queried(mut state: State<'_>, source: u32, iid: [u8; 16], next: Rotating) -> Stepped {
    if state.objects.kind_ref(source).is_some() {
        return answered(state, next, &Returned { value: E_NOINTERFACE, blocks: Vec::new() });
    }
    call(&mut state, source, QUERY_INTERFACE, [Argument::Block(iid.to_vec()), Argument::Block(vec![0; 4])], next)
}

/// 画素を読む道: 源の形式を聞く。
fn formatted(state: &mut State<'_>, asking: Asking) -> Stepped {
    call(state, asking.source, GET_PIXEL_FORMAT, [Argument::Block(vec![0; 16])], Rotating::Formatted(asking))
}

/// 大きさを聞く。
fn sized(state: &mut State<'_>, source: u32, next: Rotating) -> Stepped {
    call(state, source, GET_SIZE, [Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])], next)
}

/// 画素を読む道に移った後で、足した参照を返してから `code` を返す。`kept` なら先に源の参照を足す。
fn returned_refs(state: &mut State<'_>, asking: Asking, kept: bool, code: u32) -> Stepped {
    let mut rest = Vec::new();
    if kept {
        rest.push((asking.source, ADD_REF));
    }
    if asking.transform != 0 {
        rest.extend([(asking.transform, RELEASE), (asking.source, RELEASE), (asking.transform, RELEASE)]);
    }
    series(state, rest, code)
}

/// [`sized`] の答え。
fn size_in(returned: &Returned) -> Result<Size, Halt> {
    let word = |at: usize| returned.blocks.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or_else(foreign);
    Ok(Size { width: word(0)?, height: word(1)? })
}

/// まだ初期化していない向きの変換を `turned` にする。初期化した後なら偽。
fn became(state: &mut State<'_>, this: u32, turned: Object) -> Result<bool, Halt> {
    let held = state.objects.kind_mut(this).ok_or_else(foreign)?;
    if !matches!(held, Object::Turner(Turning::New | Turning::Refused(_))) {
        return Ok(false);
    }
    *held = turned;
    Ok(true)
}

/// 源が戻った後。
pub(super) fn answered(mut state: State<'_>, next: Rotating, returned: &Returned) -> Stepped {
    let result = returned.value;
    match next {
        Rotating::Planar(asking) => {
            alone(result)?;
            queried(state, asking.source, IID_TRANSFORM, Rotating::Transform(asking))
        }
        Rotating::Transform(asking) => {
            if failed(result) {
                return formatted(&mut state, asking);
            }
            let found = returned.blocks.get(1).and_then(|bytes| bytes.first_chunk()).ok_or_else(foreign)?;
            let asking = Asking { transform: u32::from_le_bytes(*found), ..asking };
            call(&mut state, asking.source, ADD_REF, [], Rotating::SourceHeld(asking))
        }
        Rotating::SourceHeld(asking) => call(&mut state, asking.transform, ADD_REF, [], Rotating::TransformHeld(asking)),
        Rotating::TransformHeld(asking) => {
            let args = [Argument::Value(asking.options), Argument::Block(vec![0; 4])];
            call(&mut state, asking.transform, SUPPORTS, args, Rotating::Supports(asking))
        }
        Rotating::Supports(asking) => {
            let yes = returned.blocks.first().is_some_and(|answer| answer.iter().any(|byte| *byte != 0));
            if failed(result) || !yes {
                return formatted(&mut state, asking);
            }
            sized(&mut state, asking.source, Rotating::Sized(asking))
        }
        Rotating::Sized(asking) => {
            if failed(result) {
                return formatted(&mut state, asking);
            }
            let size = asking.turn.size(size_in(returned)?);
            let Asking { this, source, turn, options, transform } = asking;
            if !became(&mut state, this, Object::GuestDirect(Direct { source, transform, options, turn, size }))? {
                return refused(Refusal::WrongState);
            }
            series(&mut state, vec![(transform, RELEASE)], 0)
        }
        Rotating::Formatted(asking) => {
            if failed(result) {
                return returned_refs(&mut state, asking, false, result);
            }
            let guid = returned.blocks.first().and_then(|bytes| bytes.first_chunk()).ok_or_else(foreign)?;
            let format = format_of(*guid).ok_or(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into()))?;
            if asking.turn.swaps() && format.bits() >= 8 {
                return queried(state, asking.source, IID_BITMAP, Rotating::Bitmap(asking, format));
            }
            sized(&mut state, asking.source, Rotating::Read(asking, format))
        }
        Rotating::Bitmap(asking, format) => {
            alone(result)?;
            sized(&mut state, asking.source, Rotating::Read(asking, format))
        }
        Rotating::Read(asking, format) => {
            if failed(result) {
                return returned_refs(&mut state, asking, false, result);
            }
            let size = asking.turn.size(size_in(returned)?);
            let outside = Outside { source: asking.source, turn: asking.turn, format, size };
            if !became(&mut state, asking.this, Object::GuestTurner(outside))? {
                return refused(Refusal::WrongState);
            }
            returned_refs(&mut state, asking, true, result)
        }
        Rotating::Releasing { rest, code } => series(&mut state, rest, code),
    }
}

/// 源がほかのインターフェイスに答えないこと。
fn alone(result: u32) -> Result<(), Halt> {
    if failed(result) { Ok(()) } else { Err(Halt::Refused(WindowscodecsCase::ForeignInterface.into())) }
}

