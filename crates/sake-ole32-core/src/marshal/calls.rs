//! インターフェイスの受け渡し (`CoMarshalInterface`・`CoUnmarshalInterface`・`CoReleaseMarshalData`・
//! `CoMarshalInterThreadInterfaceInStream`・`CoGetInterfaceAndReleaseStream`)。
//!
//! 参照の数え方と流れの形は [`super`]。同じアパートメントの取り出しだけを扱い、ほかのアパートメント (代理が要る) と、ole32 の流れで
//! ない流れと、IMarshal を持つオブジェクトは扱わない使い方。全て Windows 実機 (guest/comarshal.golden) で測った。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Slot};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Home, Mark};
use crate::cases::Ole32Case;
use crate::classobj::calls::{CO_E_NOTINITIALIZED, refused};
use crate::coinit::Apartment;
use crate::guid::Clsid;
use crate::registry::{Done, Errand, Registry, StreamAsk};

mod give;
mod take;
#[cfg(test)]
mod tests;

pub use give::{CoMarshalInterThreadInterfaceInStream, CoMarshalInterface};
pub use take::{CoGetInterfaceAndReleaseStream, CoReleaseMarshalData, CoUnmarshalInterface};

/// 受け渡しを作る途中の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 渡すオブジェクト。
    object: u32,
    /// 口の IID。
    iid: Clsid,
    /// MSHLFLAGS。
    flags: u32,
    /// 書く流れ。
    stream: Va,
    /// CoMarshalInterThreadInterfaceInStream の出力先。
    out: Option<WordOut>,
    /// 持つアパートメント。
    home: Home,
}

/// 流れから控えを読む途中の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Taking {
    /// 読む流れ。
    stream: Va,
    /// 呼んだスレッドのアパートメント。
    home: Home,
    /// 読んだ後にすること。
    purpose: Purpose,
}

/// 控えを読んだ後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Purpose {
    /// 控えの数を減らす。
    Discard,
    /// 口を取り出す。
    Fetch {
        /// 求める IID の番地。
        iid: Va,
        /// 出力先。
        out: WordOut,
        /// 読んだ流れを放すか。
        release: bool,
    },
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 流れを作っている。流れの分かっていない仕事を続ける。
    Opened(Job),
    /// IMarshal を尋ねた。
    AskedMarshal(Job),
    /// IUnknown を尋ねた。
    AskedIdentity(Job),
    /// 口を尋ねた。
    AskedFace {
        /// 仕事。
        job: Job,
        /// IUnknown のポインタ。
        identity: u32,
    },
    /// 口の参照をもう一つ取った。
    Added {
        /// 仕事。
        job: Job,
        /// IUnknown のポインタ。
        identity: u32,
        /// 口のポインタ。
        pointer: u32,
    },
    /// 流れに OBJREF を書いた。
    Written {
        /// 仕事。
        job: Job,
        /// 余った参照。
        spare: Vec<u32>,
    },
    /// 作った流れの位置を始まりへ戻した。
    Rewound {
        /// 作った流れ。
        stream: Va,
        /// 流れの出力先。
        out: WordOut,
        /// 余った参照。
        spare: Vec<u32>,
    },
    /// 参照を一つ放した。
    Releasing {
        /// まだ放していない参照 (後ろから放す)。
        rest: Vec<u32>,
        /// 関数の答え。
        answer: u32,
    },
    /// 流れから OBJREF の先頭を読んだ。
    Head(Taking),
    /// 流れから OBJREF の残りを読んだ。
    Rest {
        /// 仕事。
        taking: Taking,
        /// 読んである先頭。
        head: Vec<u8>,
    },
    /// 読んだ流れを放した。
    Dropped {
        /// 仕事。
        taking: Taking,
        /// 読んだ控えの指し方か、読めなかったときの答え。
        mark: Result<Mark, u32>,
    },
    /// 取り出しの QueryInterface が戻った。
    Unmarshaled(Mark),
}

/// 一手。
type Flow = Step<Errand, Next>;

/// 答え `answer` で終える。
const fn finish(answer: u32) -> Flow {
    Step::Done(Answer::new(answer))
}

/// 流れに `ask` を頼み、`next` へ進む。
const fn stream(ask: StreamAsk, next: Next) -> Flow {
    Step::Ask(Errand::Stream(ask), next)
}

/// 続きと違う頼みの済み方が届いた。
const fn mismatched() -> Halt {
    Halt::Broken(Broken::State("受け渡しの続きに、別の頼みの済み方が届いた"))
}

/// 呼んだスレッドのアパートメント。一本はスレッドごと、複数は一つで、初期化していなければ `None`。
///
/// # Errors
///
/// 初期化していないで、ほかに複数のスレッドのアパートメントがあれば扱わない。
fn home(state: &Registry<'_>) -> Result<Option<Home>, Halt> {
    let Some(entered) = state.com.entered.get(&state.thread) else {
        return if state.com.has_multi() { Err(refused(Ole32Case::MarshalImplicitMta)) } else { Ok(None) };
    };
    let apartment = entered.apartment;
    Ok(Some(match apartment {
        Apartment::Single => Home::Single(state.thread),
        Apartment::Multi => Home::Multi,
    }))
}

/// 流れが ole32 の流れであること。
fn own_stream(state: &Registry<'_>, stream: Va) -> Result<(), Halt> {
    if state.streams.owns(stream) { Ok(()) } else { Err(refused(Ole32Case::MarshalForeignStream)) }
}

/// `object` の表の `slot` 番目を `rest` で呼び、`next` へ進む。
fn call(state: &mut Registry<'_>, object: u32, slot: Slot, rest: Vec<Argument>, next: Next) -> Result<Flow, Halt> {
    Ok(Step::Ask(Errand::Plain(state.method(object, slot, rest)?), next))
}

/// `rest` を後ろから Release し、尽きれば `answer` を返す。
fn release(state: &mut Registry<'_>, mut rest: Vec<u32>, answer: u32) -> Result<Flow, Halt> {
    match rest.pop() {
        Some(object) => call(state, object, Slot::RELEASE, Vec::new(), Next::Releasing { rest, answer }),
        None => Ok(finish(answer)),
    }
}

/// `pointers` を順に Release してから `answer` を返す。
fn release_all(state: &mut Registry<'_>, mut pointers: Vec<u32>, answer: u32) -> Result<Flow, Halt> {
    pointers.reverse();
    release(state, pointers, answer)
}

/// 頼みが済んだ後の一手。
fn proceed(state: &mut Registry<'_>, next: Next, done: Done) -> Result<Flow, Halt> {
    match next {
        Next::Opened(job) => give::opened(state, job, done),
        Next::AskedMarshal(job) => give::asked_marshal(state, job, done),
        Next::AskedIdentity(job) => give::asked_identity(state, job, done),
        Next::AskedFace { job, identity } => give::asked_face(state, job, identity, done),
        Next::Added { job, identity, pointer } => give::added(state, job, identity, pointer),
        Next::Written { job, spare } => give::written(state, job, spare),
        Next::Rewound { stream, out, spare } => give::rewound(state, stream, out, spare),
        Next::Releasing { rest, answer } => release(state, rest, answer),
        Next::Head(taking) => take::head(state, taking, done),
        Next::Rest { taking, head } => take::rest(state, taking, head, done),
        Next::Dropped { taking, mark } => take::concluded(state, taking, mark),
        Next::Unmarshaled(mark) => take::unmarshaled(state, mark, done),
    }
}

/// 初期化していないスレッドの答え。
const NOT_INITIALIZED: Flow = finish(CO_E_NOTINITIALIZED);

/// 受け渡しの関数を、始め方 `$start` で作る。
macro_rules! marshalling {
    ($(#[$doc:meta])* $name:ident($($args:ty),*), $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl sake_winapi::step::Operation for $name {
            type Args = ($($args,)*);
            type State<'a> = Registry<'a>;
            type Ask = crate::registry::Errand;
            type Next = super::Next;

            fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<super::Flow, Halt> {
                $start(&mut state, args)
            }

            fn resume(mut state: Self::State<'_>, next: super::Next, done: Done) -> Result<super::Flow, Halt> {
                super::proceed(&mut state, next, done)
            }
        }
    };
}
use marshalling;
