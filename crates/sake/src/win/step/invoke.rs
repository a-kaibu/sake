//! ゲストの関数を呼ぶ頼み ([`Invoke`]) の運び方。呼んだ関数が戻るまで、続きを積んで待つ。

use core::fmt::Debug;

use sake_save::Save;
use sake_winapi::invoke::{Argument, Floating, Guarded, Invoke, Reporting, Returned};

use super::{Arrived, Called, Carried, Carry, Keep};
use crate::end::End;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::{Ctx, DllState};
use crate::win::Reply;

/// 頼み `invoke` の呼び出し。戻った後は `then`。
fn called(invoke: Invoke, then: Then) -> Reply {
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Arg::Value(value),
        Argument::LongPtr(value) => Arg::Exact(value),
        Argument::Double(value) => Arg::Double(value),
        Argument::Block(bytes) => Arg::Record(bytes),
    });
    Reply::Call(Callback { target: invoke.target, args: args.collect(), then })
}

/// 頼み `invoke` の呼び出し。戻り値は捨てて 0 を返す (誤りを知らせる呼び返しなど)。
///
/// # 契約
/// - 後: 引数はそのまま @test(sake::guests gluquad::the_default_host_matches_windows)
#[must_use]
pub fn told(invoke: Invoke) -> Reply {
    called(invoke, Then::Value(0))
}

/// 裏のスレッドから呼ぶ頼み `invoke` の呼び出し。戻ったら裏のスレッドの次の一回分へ移る。
///
/// # 契約
/// - 後: 引数はそのまま @test(sake::guests wininetasync::the_default_host_matches_windows)
#[must_use]
pub fn served(invoke: Invoke) -> Reply {
    called(invoke, Then::Service)
}

impl<D: DllState> Carry<D> for Floating {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        Ok(Carried::Later(called(self.0, Then::StepSingle(Called::Asked(keep.resume())))))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D>>::received(arrived)
    }
}

impl<D: DllState> Carry<D> for Guarded {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        Ok(Carried::Later(called(self.0, Then::StepGuarded(Called::Asked(keep.resume())))))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D>>::received(arrived)
    }
}

impl<D: DllState> Carry<D> for Invoke {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        Ok(Carried::Later(called(self, keep.then())))
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        let (value, blocks) = arrived.returned()?;
        Ok(Returned { value, blocks: blocks.to_vec() })
    }
}

impl<D: DllState> Carry<D> for Reporting {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        if let Some(error) = self.error {
            let thread = ctx.thread();
            let (win, env) = ctx.whole();
            win.keep_guest_error(env, thread, error)?;
        }
        self.invoke.carry(ctx, keep)
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D>>::received(arrived)
    }
}
