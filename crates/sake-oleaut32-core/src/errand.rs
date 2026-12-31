//! 途中でゲストの AddRef・Release・QueryInterface を呼ぶ処理 (VARIANT と、放すものを持つ SAFEARRAY)。
//!
//! 処理は小さな手順 [`Op`] の積み重ね [`Errand`] で、上から一つずつ進める ([`run`])。オブジェクトの関数を呼ぶ手順に来たら、残りの手順を持って
//! ゲストへ渡り、戻ったら続きから進む。手順が HRESULT で失敗すれば、残りのうち後始末 ([`Op::on_failure`]) だけを進めて、その HRESULT を返す。
//!
//! 全て Windows 実機 (guest/varhold.golden・guest/saown.golden・guest/sause.golden・guest/varflag.golden) で測った。

use sake_save::Save;
use sake_variant::locale::Locale;
use sake_winapi::alloc::Dated;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::word::Word;

use crate::bstr::shared;
use crate::cases::Oleaut32Case;
use crate::holding::{self, retype};
use crate::safearray::make::guest;
use crate::safearray::{Fail, S_OK, copy, destroy, elements, redim};
use crate::variant::Speaking;

mod op;
pub use op::Op;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 処理が借りる、メモリとヒープと日付と、プロセスのロケールと番地の幅。
pub struct Calling<'a> {
    /// メモリとヒープと日付。
    pub machine: &'a mut dyn Dated,
    /// 既定のロケール。
    pub default: Locale,
    /// 呼んだプログラムの番地の幅。
    pub word: Word,
}

impl Calling<'_> {
    /// 値を扱う手順が借りる形。
    pub fn speaking(&mut self) -> Speaking<'_> {
        Speaking { machine: &mut *self.machine, default: self.default }
    }

    /// 呼んだプロセスのメモリ。
    pub fn memory(&mut self) -> Guest<'_> {
        guest(&mut *self.machine)
    }
}

/// 残りの手順と、終わったときの答え。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Errand {
    /// 残りの手順。後ろから進める。
    ops: Vec<Op>,
    /// 全て進めたときの答え。
    answer: u32,
    /// QueryInterface の答えを待つ (種類, 行き先)。
    asked: Option<(u16, u32)>,
}

impl Errand {
    /// 空の処理。
    #[must_use]
    pub const fn new() -> Errand {
        Errand { ops: Vec::new(), answer: S_OK, asked: None }
    }

    /// 次に進める手順を `ops` にする。
    ///
    /// # 契約
    /// - 後: `ops` を前から順に進めてから、今の残りを進める @kani(oleaut_work_order)
    #[flux_rs::spec(fn(&mut Errand, &[Op]))]
    pub fn next(&mut self, ops: &[Op]) {
        self.ops.extend(ops.iter().rev());
    }

    /// 失敗 `code` で、残りを後始末だけにする。
    ///
    /// # 契約
    /// - 後: 答えは `code` で、残りは [`Op::on_failure`] の手順が元の順に並ぶ @test(a_failure_keeps_only_the_cleanup)
    #[flux_rs::spec(fn(&mut Errand, u32))]
    fn fail(&mut self, code: u32) {
        self.answer = code;
        let mut kept = Vec::new();
        for op in &self.ops {
            if let Some(cleanup) = op.on_failure() {
                kept.push(cleanup);
            }
        }
        self.ops = kept;
    }
}

impl Default for Errand {
    fn default() -> Self {
        Self::new()
    }
}

/// 一手。
type Flow = Step<Invoke, Errand>;

/// オブジェクト `object` の表の `slot` 番目を `rest` で呼ぶ頼み。
fn ask(state: &mut Calling<'_>, object: u32, slot: Slot, rest: Vec<Argument>) -> Result<Invoke, Halt> {
    let word = state.word;
    Invoke::method(&mut state.memory(), (ComObject(object), word), slot, rest)
}

/// 手順 `op` を進める。ゲストの関数を呼ぶなら、その頼み。
fn step(state: &mut Calling<'_>, work: &mut Errand, op: Op) -> Result<Option<Invoke>, Fail> {
    match op {
        Op::Keep(0) | Op::Release(0) => {}
        Op::Keep(object) => return Ok(Some(ask(state, object, Slot::ADD_REF, Vec::new())?)),
        Op::Release(object) => return Ok(Some(ask(state, object, Slot::RELEASE, Vec::new())?)),
        Op::FreeText(string) => shared::release(&mut *state.machine, Va::new(string))?,
        Op::Word { at, word } => {
            let bytes = state.word.address(word);
            state.memory().write(Va::new(at), &bytes)?;
        }
        Op::Kind { at, kind } => state.memory().write(Va::new(at), &kind.to_le_bytes())?,
        Op::Clear { at, quiet } => holding::clear(state, work, at, quiet)?,
        Op::Place { to, from } => holding::place(state, work, to, from)?,
        Op::Follow { to, from, nested } => holding::follow(state, work, to, from, nested)?,
        Op::Store { to, words } => holding::deliver(state, to, words)?,
        Op::Drop(words) => holding::release(state, work, words)?,
        Op::Ask { object, kind, to } => {
            work.asked = Some((kind, to));
            let rest = vec![Argument::Block(crate::change::interface(kind).to_vec()), Argument::Block(state.word.address(0))];
            return Ok(Some(ask(state, object, Slot::QUERY_INTERFACE, rest)?));
        }
        Op::Elements(elements) => elements::step(state, work, elements)?,
        Op::Finish { array, bytes, whole } => destroy::finish(state, array, bytes, whole)?,
        Op::Resize(change) => redim::resize(state, change)?,
        Op::Made { array, out } => {
            let bytes = state.word.address(array);
            state.memory().write(Va::new(out), &bytes)?;
        }
        Op::Discard { array, out } => copy::discard(state, work, array, out)?,
        Op::Unlock(array) => destroy::unlock(state, array)?,
    }
    Ok(None)
}

/// 処理 `work` を、ゲストの関数を呼ぶか終わるまで進める。
///
/// 手順は VARIANT か配列の要素一つにつき決まった数しか増えないので、必ず終わる。
fn run(state: &mut Calling<'_>, mut work: Errand) -> Result<Flow, Halt> {
    while let Some(op) = work.ops.pop() {
        match step(state, &mut work, op) {
            Ok(None) => {}
            Ok(Some(invoke)) => return Ok(Step::Ask(invoke, work)),
            Err(Fail::Code(code)) => work.fail(code),
            Err(Fail::Halt(halt)) => return Err(halt),
        }
    }
    Ok(Step::Done(Answer::new(work.answer)))
}

/// 始めの手順を積む `first` を行ってから、処理を進める。
pub(crate) fn begin(mut state: Calling<'_>, first: impl FnOnce(&mut Calling<'_>, &mut Errand) -> Result<(), Fail>) -> Result<Flow, Halt> {
    let mut work = Errand::new();
    match first(&mut state, &mut work) {
        Ok(()) => {}
        Err(Fail::Code(code)) => work.fail(code),
        Err(Fail::Halt(halt)) => return Err(halt),
    }
    run(&mut state, work)
}

/// 呼んだゲストの関数が戻った所から進める。QueryInterface が断れば残りを後始末だけにしてその答え、受け取ったものは行き先へ書く。
/// AddRef と Release の答えは見ない。
pub(crate) fn resume(mut state: Calling<'_>, mut work: Errand, returned: &Returned) -> Result<Flow, Halt> {
    if let Some((kind, to)) = work.asked.take() {
        if returned.value.cast_signed() < 0 {
            work.fail(returned.value);
        } else {
            let Some(&bytes) = returned.blocks.last().and_then(|bytes| bytes.first_chunk::<4>()) else {
                return Err(Halt::Refused(Oleaut32Case::QueriedUnread.into()));
            };
            retype::given(&mut work, to, kind, u32::from_le_bytes(bytes));
        }
    }
    run(&mut state, work)
}

/// 途中でゲストを呼びうる関数の、一つ分の [`Operation`](sake_winapi::step::Operation)。`$first` が始めの手順を積む。
macro_rules! errand {
    ($(#[$doc:meta])* $name:ident($args:ty) => $first:path) => {
        $(#[$doc])*
        pub struct $name;

        impl sake_winapi::step::Operation for $name {
            type Args = $args;
            type State<'a> = $crate::errand::Calling<'a>;
            type Ask = sake_winapi::invoke::Invoke;
            type Next = $crate::errand::Errand;

            fn start(state: Self::State<'_>, args: Self::Args) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                $crate::errand::begin(state, |state, work| $first(state, work, args))
            }

            fn resume(state: Self::State<'_>, next: Self::Next, returned: sake_winapi::invoke::Returned) -> Result<sake_winapi::step::Step<Self::Ask, Self::Next>, sake_winapi::step::Halt> {
                $crate::errand::resume(state, next, &returned)
            }
        }
    };
}
pub(crate) use errand;

