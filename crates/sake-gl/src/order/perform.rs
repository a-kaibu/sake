//! 描く先の面の要る呼び出し ([`Order`]) を、殻に頼んで行う形の関数。

use core::marker::PhantomData;

use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Order;
use crate::view::View;

/// 呼び出し `0` を今の文脈で行う頼み。作っているリストがあれば、殻が取っておく。
#[derive(Clone, Debug, PartialEq)]
pub struct Perform(pub Order);

impl Ask for Perform {
    type Reply = ();
}

/// ゲストのメモリを読んで、行う呼び出しを一つ作る関数。
pub trait Makes {
    /// 引数の組。
    type Args: PortableArgs;

    /// 行う呼び出し。引数の誤りは文脈に残して `None`。
    ///
    /// # Errors
    ///
    /// 読めない番地か、扱わない使い方。
    fn make(state: View<'_>, args: Self::Args) -> Result<Option<Order>, Halt>;
}

/// [`Makes`] の呼び出しを行う関数。
#[derive(Debug)]
pub struct Issue<M>(PhantomData<M>);

impl<M: Makes> Operation for Issue<M> {
    type Args = M::Args;
    type State<'a> = View<'a>;
    type Ask = Perform;
    type Next = ();

    fn start(state: View<'_>, args: M::Args) -> Result<Step<Perform, ()>, Halt> {
        Ok(match M::make(state, args)? {
            Some(order) => Step::Ask(Perform(order), ()),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_state: View<'_>, (): (), (): ()) -> Result<Step<Perform, ()>, Halt> {
        Ok(Step::Done(Answer::new(0)))
    }
}
