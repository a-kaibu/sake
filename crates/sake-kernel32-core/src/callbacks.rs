//! 呼び返しに一つずつ渡す列挙。渡すものは始める前に全て決め、呼び返しの答えは続けるか止めるかだけを決める。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

#[cfg(test)]
mod tests;

/// 呼び返しの残り (後ろから呼ぶ)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Callbacks(Vec<Invoke>);

/// 列挙の終わりの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endings {
    /// 呼び返しが 0 を返して止めたとき。
    pub stopped: Answer,
    /// 呼び尽くしたとき。
    pub listed: Answer,
}

impl Callbacks {
    /// 手続き `target` を、引数の並び `calls` の順に呼ぶ列。
    ///
    /// # 契約
    /// - 後: 並びの順に一度ずつ呼ぶ @test(the_calls_run_in_order_until_zero)
    #[must_use]
    pub fn new(target: Va, calls: Vec<Vec<Argument>>) -> Self {
        Self(calls.into_iter().rev().map(|args| Invoke { target: target.get(), args }).collect())
    }

    /// 次の呼び出しを `ask` の頼みにする。残っていなければ `listed` と答える。
    ///
    /// # 契約
    /// - 後: 残りの初めの呼び出し。無ければ `listed` @test(the_calls_run_in_order_until_zero)
    pub fn next<A>(mut self, ask: fn(Invoke) -> A, listed: Answer) -> Step<A, Self> {
        match self.0.pop() {
            Some(invoke) => Step::Ask(ask(invoke), self),
            None => Step::Done(listed),
        }
    }

    /// 呼び返しが `reply` で戻った後。
    ///
    /// # 契約
    /// - 後: 0 なら残りを呼ばずに `stopped`、他は [`Callbacks::next`] @test(the_calls_run_in_order_until_zero)
    pub fn returned<A>(self, reply: &Returned, ask: fn(Invoke) -> A, endings: Endings) -> Step<A, Self> {
        if reply.value == 0 { Step::Done(endings.stopped) } else { self.next(ask, endings.listed) }
    }
}

/// 引数から呼び返す列を決めるだけの列挙の関数。表の行には [`Lists`] で書く。
pub trait List {
    /// 引数の組。
    type Args: PortableArgs;
    /// 借りる状態。
    type State<'a>;
    /// 呼び返しの頼み。
    type Ask: Ask<Reply = Returned> + From<Invoke>;
    /// 列挙の終わりの答え。
    const ENDINGS: Endings;

    /// 呼び返す列か、呼び返さない答え。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn list(state: Self::State<'_>, args: Self::Args) -> Result<Result<Callbacks, Answer>, Halt>;
}

/// 列挙の関数 `L` の進め方: 列を呼び、0 が返るか尽きれば [`List::ENDINGS`] の答え。
pub struct Lists<L>(PhantomData<L>);

impl<L: List> Operation for Lists<L> {
    type Args = L::Args;
    type State<'a> = L::State<'a>;
    type Ask = L::Ask;
    type Next = Callbacks;

    fn start(state: L::State<'_>, args: L::Args) -> Result<Step<L::Ask, Callbacks>, Halt> {
        Ok(match L::list(state, args)? {
            Ok(callbacks) => callbacks.next(L::Ask::from, L::ENDINGS.listed),
            Err(answer) => Step::Done(answer),
        })
    }

    fn resume(_: L::State<'_>, next: Callbacks, reply: Returned) -> Result<Step<L::Ask, Callbacks>, Halt> {
        Ok(next.returned(&reply, L::Ask::from, L::ENDINGS))
    }
}
