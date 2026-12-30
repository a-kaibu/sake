//! 参照を手放しうる関数: 表の上で済ませてから、ゲストの区画とページを返すのを頼む。

use core::marker::PhantomData;

use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::release::Free;

pub mod attached;
pub mod faces;
pub mod viewports;

/// 行う順の [`Free`] を返す頼み。
#[derive(Debug, PartialEq, Eq)]
pub struct Cleanup(pub Vec<Free>);

impl Ask for Cleanup {
    type Reply = ();
}

/// 参照を手放しうる関数の、表の上の手。
pub trait Unlinking {
    /// 引数の組。
    type Args: PortableArgs;

    /// 表を変えて戻り値を返し、返すものを `freed` へ積む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn unlink(state: Surfaces<'_>, args: Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt>;
}

/// [`Unlinking`] を [`Operation`] にする。
pub struct Unlink<T>(PhantomData<T>);

impl<T: Unlinking> Operation for Unlink<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Cleanup;
    type Next = u32;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Cleanup, u32>, Halt> {
        let mut freed = Vec::new();
        let value = T::unlink(state, args, &mut freed)?;
        Ok(if freed.is_empty() { Step::Done(Answer::new(value)) } else { Step::Ask(Cleanup(freed), value) })
    }

    fn resume(_: Surfaces<'_>, value: u32, (): ()) -> Result<Step<Cleanup, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}
