//! 答えるか、ゲストの方法を呼んでその答えをそのまま返すかの、一手で済む方法。

use core::marker::PhantomData;

use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

/// 呼んだ方法の答えをそのまま返す方法の中身。
pub trait Relayed {
    /// 引数の組。
    type Args: PortableArgs;
    /// 借りる状態。
    type State<'a>;

    /// 呼ばれたとき: 答えるか、呼ぶ方法を頼む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn call(state: Self::State<'_>, args: Self::Args) -> Result<Step<Invoke, ()>, Halt>;
}

/// [`Relayed`] の方法 `M`。
pub struct Relay<M>(PhantomData<M>);

impl<M: Relayed> Operation for Relay<M> {
    type Args = M::Args;
    type State<'a> = M::State<'a>;
    type Ask = Invoke;
    type Next = ();

    /// # 契約
    /// - 後: [`Relayed::call`] の答えか呼び出し @test(sake::guests wicproxy::the_default_host_matches_windows) @test(sake_windowscodecs_core::proxy::calls::tests::the_method_in_the_table_is_called)
    fn start(state: M::State<'_>, args: M::Args) -> Result<Step<Invoke, ()>, Halt> {
        M::call(state, args)
    }

    fn resume(_: M::State<'_>, (): (), returned: Returned) -> Result<Step<Invoke, ()>, Halt> {
        Ok(Step::Done(Answer::new(returned.value)))
    }
}
