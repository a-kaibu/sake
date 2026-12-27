//! 消えたオブジェクトの領域と区画をゲストに返すことを頼む関数の形。

use core::marker::PhantomData;

use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::lives::Cleanup;

/// 並びの順に返す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reclaim(pub Cleanup<Va>);

impl Ask for Reclaim {
    type Reply = ();
}

/// 答えと、返すものを決める関数。
pub trait Reclaiming {
    /// 引数の組。
    type Args: PortableArgs;
    /// 借りる状態。
    type State<'a>;

    /// 答える値と、返すもの。
    ///
    /// # Errors
    /// 答えずに止まる訳。
    fn run(state: Self::State<'_>, args: Self::Args) -> Result<(u32, Cleanup<Va>), Halt>;
}

/// [`Reclaiming`] の表の行。返すものがあれば返してから答える。
pub struct Releasing<R>(PhantomData<R>);

impl<R: Reclaiming> Operation for Releasing<R> {
    type Args = R::Args;
    type State<'a> = R::State<'a>;
    type Ask = Reclaim;
    type Next = u32;

    fn start(state: Self::State<'_>, args: Self::Args) -> Result<Step<Reclaim, u32>, Halt> {
        let (value, cleanup) = R::run(state, args)?;
        Ok(if cleanup.is_empty() { Step::Done(Answer::new(value)) } else { Step::Ask(Reclaim(cleanup), value) })
    }

    fn resume(_: Self::State<'_>, value: u32, (): ()) -> Result<Step<Reclaim, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}
