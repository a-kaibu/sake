//! 装置の子のオブジェクトを作る関数の形。作る物を決め、作れたら番地を出力先へ書く。

use core::marker::PhantomData;

use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::calling::{Calling, NewChild, write_words};
use crate::common::D3D_OK;

/// 作る関数の判断。
pub enum Outcome {
    /// 作って、番地を書く。
    Make(NewChild, Va),
    /// 作らずにこの値を返す。
    Answer(u32),
}

/// 一つの作る関数の、引数の読み方と判断。
pub trait Making {
    /// 引数の組。
    type Args: PortableArgs;

    /// 作る物を決める。
    ///
    /// # Errors
    /// 答えずに止まる訳。
    fn run(state: Calling<'_>, args: Self::Args) -> Result<Outcome, Halt>;
}

/// [`Making`] の表の行。
pub struct Creating<M>(PhantomData<M>);

impl<M: Making> Operation for Creating<M> {
    type Args = M::Args;
    type State<'a> = Calling<'a>;
    type Ask = NewChild;
    type Next = Va;

    fn start(state: Calling<'_>, args: M::Args) -> Result<Step<NewChild, Va>, Halt> {
        Ok(match M::run(state, args)? {
            Outcome::Make(child, out) => Step::Ask(child, out),
            Outcome::Answer(value) => Step::Done(Answer::new(value)),
        })
    }

    /// 作れた番地を出力先へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない出力先なら止まる
    /// - 後: 番地を書いて D3D_OK @test(crate::d3d9::query::calls::tests::a_query_is_made_only_when_it_can_be)
    fn resume(mut state: Calling<'_>, out: Va, made: u32) -> Result<Step<NewChild, Va>, Halt> {
        write_words(&mut state.guest, out, &[made])?;
        Ok(Step::Done(Answer::new(D3D_OK)))
    }
}
