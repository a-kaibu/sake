//! 葉の DLL にも頼む処理の関数の行 (`api!(Dll, "名前", step(ビュー, via 運び手) 型)`)。
//!
//! 頼みの運び方は、頼みの型ではなく運び手の型 `P` に付ける。運び手は行を持つ crate の型なので、切り出した crate の頼みを、その crate の
//! 他の処理 (WMI や葉の DLL の作り手) へ運べる。

use core::fmt::Debug;

use sake_save::Save;

use super::{Arrived, Ask, At, Call, Carried, Env, Keep, Loans, Operation, PortableArgs, Reply, Resume, Windows, read, state};
use super::driving::driven;
use crate::end::End;
use crate::win::ctx::{Ctx, DllState, SetsLastError, Within, requesting};
use crate::win::leaf::Requests;

/// DLL `D` の関数の頼み `A` の運び手。
pub trait Port<D: DllState, A: Ask> {
    /// 頼みを始める。
    ///
    /// # Errors
    ///
    /// 頼みを始められない。
    fn carry<N: Save + Clone + Debug + 'static>(ask: A, ctx: &mut Ctx<'_, '_, D>, requests: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<A::Reply, N>, End>;

    /// 届いたものを、頼みの答えにする。
    ///
    /// # Errors
    ///
    /// 届いたものが頼みと違う。
    fn received(arrived: Arrived<'_>) -> Result<A::Reply, End>;
}

/// 葉の DLL にも頼む、途中で止まる関数 `O` を始める。
///
/// # Errors
///
/// 引数を読めないか、頼みを始められないか、関数が答えずに止まった。
pub fn begin_ported<D: SetsLastError + DllState<Lent = Within, Side = Within, Under = Within>, O: Operation, P: Port<D, O::Ask>>(
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    requesting(
        |ctx: &mut Ctx<'_, '_, D>, mut requests: Requests<'_, '_>, args| {
            let step = O::start(view(ctx), args);
            driven::<D, O>(ctx, |ctx, next, reply| O::resume(view(ctx), next, reply), |ask, ctx, keep| P::carry(ask, ctx, &mut requests, keep), call.api, step)
        },
        (loans, process),
        call,
        read::<O::Args>(call),
        O::Args::any_drawing_dc,
    )
}

/// 葉の DLL にも頼む、途中で止まる関数 `O` を、済んだ頼みの答えで続ける。
///
/// # Errors
///
/// 別の関数の続きか、頼みを始められないか、関数が答えずに止まった。
pub fn proceed_ported<D: SetsLastError + DllState<Lent = Within, Side = Within, Under = Within>, O: Operation, P: Port<D, O::Ask>>(
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    (win, env): (&mut Windows, &mut Env<'_>),
    at: At,
    Resume { api, next }: Resume,
    arrived: Arrived<'_>,
) -> Result<Reply, End> {
    let next = next.take::<O::Next>().ok_or_else(|| state("別の関数の続き"))?;
    let reply = P::received(arrived)?;
    let mut ctx = Ctx::new(win, env, at);
    let mut requests = Requests::new(loans);
    let step = O::resume(view(&mut ctx), next, reply);
    driven::<D, O>(&mut ctx, |ctx, next, reply| O::resume(view(ctx), next, reply), |ask, ctx, keep| P::carry(ask, ctx, &mut requests, keep), api, step)
}
