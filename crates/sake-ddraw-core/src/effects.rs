//! 表を変えた後に、表の外へ頼む手: 区画とページの返却と、主面の画面への見せ直し。

use smallvec::SmallVec;
use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::release::Free;

/// 表の外へ頼む手の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// 表から外したものを返す。
    Free(Vec<Free>),
    /// 面が排他の協調レベルの主面なら、画素を画面へ見せる。
    Present(u32),
}

impl Ask for Effect {
    type Reply = ();
}

/// 順に頼む手。一つまでは確保しない。
pub type Effects = SmallVec<[Effect; 1]>;

/// 手を待つ間に持つもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rest {
    /// 残りの手。
    effects: Effects,
    /// 全て終えたときの答え。
    value: u32,
}

/// 表の上の手と、その後に頼む手を持つ関数。
pub trait Effecting {
    /// 引数の組。
    type Args: PortableArgs;

    /// 表を変えて戻り値を返し、表の外へ頼む手を行う順に `effects` へ積む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn run(state: Surfaces<'_>, args: Self::Args, effects: &mut Effects) -> Result<u32, Halt>;
}

/// 返すものがあれば、返す手を `effects` へ積む。
pub fn freeing(freed: Vec<Free>, effects: &mut Effects) {
    if !freed.is_empty() {
        effects.push(Effect::Free(freed));
    }
}

/// 次の手を頼む。無ければ答える。
fn advance(mut rest: Rest) -> Step<Effect, Rest> {
    if rest.effects.is_empty() {
        return Step::Done(Answer::new(rest.value));
    }
    let effect = rest.effects.remove(0);
    Step::Ask(effect, rest)
}

/// [`Effecting`] を [`Operation`] にする。
pub struct Effected<T>(PhantomData<T>);

impl<T: Effecting> Operation for Effected<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Effect;
    type Next = Rest;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Effect, Rest>, Halt> {
        let mut effects = Effects::new();
        let value = T::run(state, args, &mut effects)?;
        Ok(advance(Rest { effects, value }))
    }

    fn resume(_: Surfaces<'_>, rest: Rest, (): ()) -> Result<Step<Effect, Rest>, Halt> {
        Ok(advance(rest))
    }
}
