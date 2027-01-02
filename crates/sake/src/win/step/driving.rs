//! 途中で止まる関数を、始めて、頼みが済むたびに続ける。

use sake_winapi::step::{Ask, Halt, Operation, Step};

use super::{Arrived, Carried, Carry, Keep, Resume, answered, halted};
use crate::end::End;
use crate::win::api::{Api, At, Call};
use crate::win::ctx::{Ctx, SetsLastError, alone};
use crate::win::leaf::Loans;
use crate::win::portable::{PortableArgs, read};
use crate::win::{Env, Reply, Windows, state};

/// 関数 `O` の一手か、止まった訳。
pub(super) type Taken<O> = Result<Step<<O as Operation>::Ask, <O as Operation>::Next>, Halt>;

/// 頼みの運び手 `carry` で、関数が答えるか、頼みがその場で済まなくなるまで進める。
pub(super) fn driven<D: SetsLastError, O: Operation>(
    ctx: &mut Ctx<'_, '_, D>,
    resume: impl Fn(&mut Ctx<'_, '_, D>, O::Next, <O::Ask as Ask>::Reply) -> Taken<O>,
    mut carry: impl FnMut(O::Ask, &mut Ctx<'_, '_, D>, Keep<O::Next>) -> Result<Carried<<O::Ask as Ask>::Reply, O::Next>, End>,
    api: &'static Api,
    mut step: Taken<O>,
) -> Result<Reply, End> {
    loop {
        match step {
            Ok(Step::Done(answer)) => return answered(ctx, answer),
            Ok(Step::Ask(ask, next)) => match carry(ask, ctx, Keep { api, next })? {
                Carried::Now(reply, Keep { next, .. }) => step = resume(ctx, next, reply),
                Carried::Later(reply) => return Ok(reply),
            },
            Err(halt) => return halted(api.name, ctx.at(), halt),
        }
    }
}

/// 途中で止まる関数 `O` を始める。
///
/// # Errors
///
/// [`plain`] のものと、頼みを始められない。
pub fn begin<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    begin_lent::<D, O>(|ctx, args| O::start(view(ctx), args), |ctx, next, reply| O::resume(view(ctx), next, reply), loans, process, call)
}

/// 途中で止まる関数 `O` を、始め方 `start` で始める。頼みが済むたびに `resume` で続ける (ビューの作った値を書き換えながら貸す行が使う)。
///
/// # Errors
///
/// [`plain`] のものと、頼みを始められない。
pub fn begin_lent<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    start: impl FnOnce(&mut Ctx<'_, '_, D>, O::Args) -> Taken<O>,
    resume: impl Fn(&mut Ctx<'_, '_, D>, O::Next, <O::Ask as Ask>::Reply) -> Taken<O>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    alone(
        |ctx: &mut Ctx<'_, '_, D>, args| {
            let step = start(ctx, args);
            driven::<D, O>(ctx, &resume, Carry::carry, call.api, step)
        },
        (loans, process),
        call,
        read::<O::Args>(call),
        O::Args::any_drawing_dc,
    )
}

/// 途中で止まる関数 `O` を、済んだ頼みの答えで続ける。
///
/// # Errors
///
/// 別の関数の続きか、DLL の状態を借りられないか、関数が答えずに止まった。
pub fn proceed<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    at: At,
    resuming: Resume,
    arrived: Arrived<'_>,
) -> Result<Reply, End> {
    proceed_lent::<D, O>(|ctx, next, reply| O::resume(view(ctx), next, reply), loans, process, at, resuming, arrived)
}

/// [`begin_lent`] で始めた関数 `O` を、済んだ頼みの答えで続ける。
///
/// # Errors
///
/// 別の関数の続きか、DLL の状態を借りられないか、関数が答えずに止まった。
pub fn proceed_lent<D: SetsLastError, O: Operation<Ask: Carry<D>>>(
    resume: impl Fn(&mut Ctx<'_, '_, D>, O::Next, <O::Ask as Ask>::Reply) -> Taken<O>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    at: At,
    Resume { api, next }: Resume,
    arrived: Arrived<'_>,
) -> Result<Reply, End> {
    let next = next.take::<O::Next>().ok_or_else(|| state("別の関数の続き"))?;
    let reply = <O::Ask as Carry<D>>::received(arrived)?;
    let mut ctx = super::super::leaf::enter::<D>(loans, process, at)?;
    let step = resume(&mut ctx, next, reply);
    driven::<D, O>(&mut ctx, &resume, Carry::carry, api, step)
}
