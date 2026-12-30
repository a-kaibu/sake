//! ゲストの関数を呼ぶ頼み ([`Invoke`]) の運び方。呼んだ関数が戻るまで、続きを積んで待つ。

use core::fmt::Debug;

use sake_save::Save;
use sake_winapi::invoke::{Argument, Invoke, Returned};

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::win::callback::{Arg, Callback};
use crate::win::ctx::{Ctx, DllState};
use crate::win::{Reply, state};

impl<D: DllState> Carry<D> for Invoke {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        let args = self.args.into_iter().map(|argument| match argument {
            Argument::Value(value) => Arg::Value(value),
            Argument::Block(bytes) => Arg::Block(bytes),
        });
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args: args.collect(), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        match arrived {
            Arrived::Returned(value, blocks) => Ok(Returned { value, blocks: blocks.to_vec() }),
            Arrived::Woken(_) => Err(state("関数の戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
