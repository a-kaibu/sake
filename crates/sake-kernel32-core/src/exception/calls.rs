//! 未処理の例外の関数と、ベクタ化されたハンドラの登録と取り外し。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_winapi::args::Number;
use sake_winapi::portable::CodeAt;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_mem::guest::Va;

use super::vectored::{List, Place, Vectored};
use crate::word::{FALSE, TRUE};

/// 例外の処理の登録の触る所。
pub trait Handlers {
    /// 未処理の例外の関数 (0 は無し)。
    fn top_filter(&mut self) -> &mut u32;

    /// ベクタ化されたハンドラの一覧。
    fn vectored(&mut self) -> &mut Vectored;
}

/// `SetUnhandledExceptionFilter(lpTopLevelExceptionFilter)`: 関数を置き換え、前の関数を返す。
///
/// # 契約
/// - 後: 前の関数 (無ければ 0) @test(the_previous_filter_is_returned)
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn set_unhandled_exception_filter(state: &mut dyn Handlers, (filter,): (CodeAt,)) -> Result<Answer, Halt> {
    Ok(Answer::new(core::mem::replace(state.top_filter(), filter.at().get())))
}

/// 一覧 `list` へ `handler` を足す。`first` が 0 なら末尾、他は先頭。
fn add(state: &mut dyn Handlers, list: List, first: Number, handler: u32) -> Result<Answer, Halt> {
    let place = if first.0 == 0 { Place::Last } else { Place::First };
    let number = state.vectored().add(list, place, handler).ok_or(Halt::Broken(Broken::State("ベクタ化されたハンドラの番号が尽きた")))?;
    Ok(Answer::new(number))
}

/// 一覧 `list` から番号の登録を外す。あれば TRUE。
fn remove(state: &mut dyn Handlers, list: List, number: Va) -> Answer {
    Answer::new(if state.vectored().remove(list, number.get()) { TRUE } else { FALSE })
}

/// `AddVectoredExceptionHandler(First, Handler)`: 登録の番号を返す。
///
/// # Errors
/// 番号が尽きた内部の障害。
pub fn add_vectored_exception_handler(state: &mut dyn Handlers, (first, handler): (Number, CodeAt)) -> Result<Answer, Halt> {
    add(state, List::Exceptions, first, handler.at().get())
}

/// `RemoveVectoredExceptionHandler(Handle)`: 外せれば TRUE。
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn remove_vectored_exception_handler(state: &mut dyn Handlers, (number,): (Va,)) -> Result<Answer, Halt> {
    Ok(remove(state, List::Exceptions, number))
}

/// `AddVectoredContinueHandler(First, Handler)`: 登録の番号を返す。
///
/// # Errors
/// 番号が尽きた内部の障害。
pub fn add_vectored_continue_handler(state: &mut dyn Handlers, (first, handler): (Number, Va)) -> Result<Answer, Halt> {
    add(state, List::Continues, first, handler.get())
}

/// `RemoveVectoredContinueHandler(Handle)`: 外せれば TRUE。
///
/// # Errors
/// なし (形を揃えるための型)。
pub fn remove_vectored_continue_handler(state: &mut dyn Handlers, (number,): (Va,)) -> Result<Answer, Halt> {
    Ok(remove(state, List::Continues, number))
}

/// EXCEPTION_EXECUTE_HANDLER。
const EXECUTE_HANDLER: u32 = 1;

/// EXCEPTION_CONTINUE_EXECUTION (-1)。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

/// 未処理の例外の関数の答え `value` への `UnhandledExceptionFilter` の答え。
///
/// # 契約
/// - 後: EXCEPTION_CONTINUE_EXECUTION (-1) はそのまま、他の値は全て EXCEPTION_EXECUTE_HANDLER (0・2・-2 も。guest/uef.golden の search・two・minus_two) @test(sake::guests uef::the_default_host_matches_windows) @kani(unhandled_filter_answer)
pub(super) const fn unhandled(value: u32) -> u32 {
    match value {
        CONTINUE_EXECUTION => CONTINUE_EXECUTION,
        _ => EXECUTE_HANDLER,
    }
}

/// `UnhandledExceptionFilter(ExceptionInfo)`: 置いてある未処理の例外の関数を、同じ EXCEPTION_POINTERS で呼ぶ。
///
/// # 契約
/// - 後: 置いた関数があれば、その答えの [`unhandled`]。無ければ EXCEPTION_EXECUTE_HANDLER。最後のエラーは変えない @test(the_filter_decides_an_unhandled_exception) @test(sake::guests uef::the_default_host_matches_windows)
pub struct UnhandledExceptionFilter;

impl Operation for UnhandledExceptionFilter {
    type Args = (Va,);
    type State<'a> = &'a mut dyn Handlers;
    type Ask = Invoke;
    type Next = ();

    fn start(state: &mut dyn Handlers, (pointers,): (Va,)) -> Result<Step<Invoke, ()>, Halt> {
        match *state.top_filter() {
            0 => Ok(Step::Done(Answer::new(EXECUTE_HANDLER))),
            target => Ok(Step::Ask(Invoke { target, args: vec![Argument::Value(pointers.get())] }, ())),
        }
    }

    fn resume(_: &mut dyn Handlers, (): (), reply: Returned) -> Result<Step<Invoke, ()>, Halt> {
        Ok(Step::Done(Answer::new(unhandled(reply.value))))
    }
}
