//! `MoveFileExA`・`W` の処理。今すぐ移すか、再起動の予定に足すかを頼む。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Given, Names, Verdict, verdict};
use crate::cases::Kernel32Case;

/// 殻に頼むこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveAsk {
    /// 今すぐ移し、その答えを呼び出しの答えにする。
    Immediate {
        /// 元の名前。
        from: Va,
        /// 先の名前。
        to: Va,
        /// 旗。
        flags: Flags,
        /// UTF-16 の版。
        wide: bool,
    },
    /// 再起動の予定に足し、元が在ったかを返す。
    Postpone {
        /// 元の名前。
        from: Va,
        /// 先の名前。`None` は消す。
        to: Option<Va>,
        /// 先に在るファイルを置き換える。
        replace: bool,
        /// UTF-16 の版。
        wide: bool,
    },
}

impl Ask for MoveAsk {
    type Reply = bool;
}

/// 予定に足した後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Postponed {
    /// 消す予定。
    #[save(1)]
    pub(super) delete: bool,
}

impl Postponed {
    /// 元が在ったか (`present`) の答え。無いファイルを消す予定は最後のエラーを変えない。
    #[must_use]
    pub fn answer(self, present: bool) -> Answer {
        Answer { value: 1, error: (present || !self.delete).then_some(sake_winapi::error::WinError::SUCCESS) }
    }
}

/// 頼みを殻の型に包む。
fn wrapped<A: From<MoveAsk>>(step: Step<MoveAsk, Postponed>) -> Step<A, Postponed> {
    match step {
        Step::Done(answer) => Step::Done(answer),
        Step::Ask(ask, next) => Step::Ask(ask.into(), next),
    }
}

/// 借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// 番地 `at` の、`N` バイトの単位の名前の引数の形。
fn given<const N: usize>(guest: &mut Guest<'_>, at: Va) -> Result<Given, Halt> {
    if at.get() == 0 {
        return Ok(Given::Null);
    }
    let unit: [u8; N] = guest.read(at).map_err(|_| Halt::Refused(Kernel32Case::MoveFlagsUnmeasured.into()))?;
    Ok(if unit == [0; N] { Given::Empty } else { Given::Named })
}

/// 一手目。`N` は文字のバイトの数。
fn start<const N: usize>(mut view: View<'_>, (from, to, flags): (Va, Va, Flags)) -> Result<Step<MoveAsk, Postponed>, Halt> {
    let names = Names { from: given::<N>(&mut view.guest, from)?, to: given::<N>(&mut view.guest, to)? };
    let verdict = verdict(flags.0, names, view.elevated).ok_or(Halt::Refused(Kernel32Case::MoveFlagsUnmeasured.into()))?;
    Ok(match verdict {
        Verdict::Immediate => Step::Ask(MoveAsk::Immediate { from, to, flags, wide: N == 2 }, Postponed { delete: false }),
        Verdict::Postpone { delete, replace } => Step::Ask(MoveAsk::Postpone { from, to: (!delete).then_some(to), replace, wide: N == 2 }, Postponed { delete }),
        Verdict::Refuse(error) => Step::Done(Answer { value: 0, error: Some(error) }),
    })
}

/// `MoveFileExA`・`W(元, 先, 旗)`。`A` は殻の頼み ([`MoveAsk`] を包む型)、`UNIT` は文字のバイトの数。
#[derive(Debug)]
pub struct MoveFileEx<A, const UNIT: usize>(PhantomData<A>);

impl<A: Ask<Reply = bool> + From<MoveAsk>, const UNIT: usize> Operation for MoveFileEx<A, UNIT> {
    type Args = (Va, Va, Flags);
    type State<'a> = View<'a>;
    type Ask = A;
    type Next = Postponed;

    fn start(view: View<'_>, args: Self::Args) -> Result<Step<A, Postponed>, Halt> {
        start::<UNIT>(view, args).map(wrapped)
    }

    fn resume(_: View<'_>, next: Postponed, present: bool) -> Result<Step<A, Postponed>, Halt> {
        Ok(Step::Done(next.answer(present)))
    }
}
