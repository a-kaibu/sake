//! `SetErrorInfo` と `GetErrorInfo` の処理。測った決まりは [`super`]。

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::{ComObject, Reserved};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::invoke::{Argument, Invoke, Slot};
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, KeepError, Operation, Step};

use super::Errors;
use crate::request::{Request, Told};

#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// IID_IErrorInfo {1CF2B120-547D-101B-8E65-08002B2BD119}。
const IID_ERROR_INFO: [u8; 16] = [0x20, 0xB1, 0xF2, 0x1C, 0x7D, 0x54, 0x1B, 0x10, 0x8E, 0x65, 0x08, 0x00, 0x2B, 0x2B, 0xD1, 0x19];

/// 呼んだスレッドから見える、エラーの情報の覚え。
pub struct Informed<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// プログラムの番地の幅。
    pub word: Word,
    /// スレッドごとの情報。
    pub errors: &'a mut Errors,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 初めて触れたスレッドの最後のエラーを 0 にした。持つ情報を入れ替える。
    Set {
        /// 新しい情報 (0 は無し)。
        new: u32,
    },
    /// 初めて触れたスレッドの最後のエラーを 0 にした。持つ情報を渡す。
    Get {
        /// 出力先。
        out: WordOut,
    },
    /// 前の情報を Release した。新しい情報を AddRef する。
    Released {
        /// 新しい情報 (0 は無し)。
        new: u32,
    },
    /// 情報に QueryInterface を頼んだ。
    Asked {
        /// 頼んだ情報。
        object: u32,
        /// 出力先。
        out: WordOut,
    },
    /// 情報の数え上げか手放しが済んだ。S_OK を返す。
    Counted,
}

/// 一手。
type Flow = Step<Request, Next>;

/// 情報 `object` の表の `slot` 番目を呼び、`next` へ進む。
fn call((guest, word): (&mut Guest<'_>, Word), object: u32, slot: Slot, rest: Vec<Argument>, next: Next) -> Result<Flow, Halt> {
    Ok(Step::Ask(Request::Call(Invoke::method(guest, (ComObject(object), word), slot, rest)?), next))
}

/// 出力先 `out` へ番地の幅の NULL を書いて `answer` を返す。
fn nothing(guest: &mut Guest<'_>, out: WordOut, answer: u32) -> Result<Flow, Halt> {
    guest.write(out.at(), &out.encoded(0))?;
    Ok(Step::Done(Answer::new(answer)))
}

/// 新しい情報 `new` を AddRef する。
fn keep((guest, word): (&mut Guest<'_>, Word), new: u32) -> Result<Flow, Halt> {
    if new == 0 { Ok(Step::Done(Answer::new(S_OK))) } else { call((guest, word), new, Slot::ADD_REF, Vec::new(), Next::Counted) }
}

/// 頼みが済んだ後の一手。
///
/// # Errors
///
/// 触れられない番地と、読めない関数の表は access violation。
fn proceed(Informed { mut guest, word, errors, thread }: Informed<'_>, next: Next, told: Told) -> Result<Flow, Halt> {
    let slot = errors.0.entry(thread).or_default();
    match (next, told) {
        (Next::Set { new }, Told::Kept) => match slot.replace(new) {
            0 => keep((&mut guest, word), new),
            old => call((&mut guest, word), old, Slot::RELEASE, Vec::new(), Next::Released { new }),
        },
        (Next::Get { out }, Told::Kept) => match slot.held {
            0 => nothing(&mut guest, out, S_FALSE),
            object => {
                let rest = vec![Argument::Block(IID_ERROR_INFO.to_vec()), Argument::Value(out.at().get())];
                call((&mut guest, word), object, Slot::QUERY_INTERFACE, rest, Next::Asked { object, out })
            }
        },
        (Next::Released { new }, Told::Returned(_)) => keep((&mut guest, word), new),
        (Next::Asked { out, .. }, Told::Returned(result)) if result.value.cast_signed() < 0 => nothing(&mut guest, out, result.value),
        (Next::Asked { object, .. }, Told::Returned(_)) => {
            if slot.give(object) {
                call((&mut guest, word), object, Slot::RELEASE, Vec::new(), Next::Counted)
            } else {
                Ok(Step::Done(Answer::new(S_OK)))
            }
        }
        (Next::Counted, Told::Returned(_)) => Ok(Step::Done(Answer::new(S_OK))),
        (Next::Set { .. } | Next::Get { .. }, Told::Returned(_)) | (Next::Released { .. } | Next::Asked { .. } | Next::Counted, Told::Kept) => {
            Err(Halt::Broken(sake_core::end::Broken::State("エラーの情報の続きに、別の頼みの済み方が届いた")))
        }
    }
}

/// 呼んだスレッドが情報に触れたと覚え、初めてなら最後のエラーを 0 にしてから `next` へ進む。
fn touched(state: Informed<'_>, next: Next) -> Result<Flow, Halt> {
    if state.errors.touch(state.thread) { Ok(Step::Ask(Request::Error(KeepError(0)), next)) } else { proceed(state, next, Told::Kept) }
}

/// エラーの情報の関数を、始め方 `$start` で作る。
macro_rules! information {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Informed<'a>;
            type Ask = Request;
            type Next = Next;

            fn start(state: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                $start(state, args)
            }

            fn resume(state: Self::State<'_>, next: Next, told: Told) -> Result<Flow, Halt> {
                proceed(state, next, told)
            }
        }
    };
}

fn set(state: Informed<'_>, (reserved, new): (Reserved, Va)) -> Result<Flow, Halt> {
    if reserved.0 == 0 { touched(state, Next::Set { new: new.get() }) } else { Ok(Step::Done(Answer::new(E_INVALIDARG))) }
}

fn get(mut state: Informed<'_>, (reserved, out): (Reserved, WordOut)) -> Result<Flow, Halt> {
    if reserved.0 == 0 { touched(state, Next::Get { out }) } else { nothing(&mut state.guest, out, E_INVALIDARG) }
}

information!(
    /// `SetErrorInfo(予約, 情報)`。
    SetErrorInfo, (Reserved, Va), set
);

information!(
    /// `GetErrorInfo(予約, 情報の出力先)`。
    GetErrorInfo, (Reserved, WordOut), get
);
