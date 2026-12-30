//! 装置の子のオブジェクトを作る頼みの運び方。どれもその場で済む。

use core::fmt::Debug;

use sake::end::{End, Unsupported};
use sake::win::step::Halt;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3d9_core::d3d9::calling::{Calling, NewChild};
use sake_d3d9_core::d3d9::query::Clock;
use sake_d3d9_core::d3d9::query::calls::Issuing;
use sake_kernel32::clock::{PERFORMANCE_FREQUENCY, performance_count};
use sake_save::Save;

use super::D3d9;
use crate::counts::clean;
use sake_d3d9_core::common::reclaim::Reclaim;
use super::object::{new_child, new_object};
use sake_d3d9_core::d3d9::setting::vertex::NewImplied;

impl Carry<D3d9> for NewChild {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let NewChild { api, device, kind } = self;
        Ok(Carried::Now(new_child(ctx, api, device, kind)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for Reclaim {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        clean(ctx, self.0)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む返す頼みに、後からの知らせが届いた"))
    }
}

impl Carry<D3d9> for NewImplied {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3d9>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(new_object(ctx, 0, self.0)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む作る頼みに、後からの知らせが届いた"))
    }
}

/// オブジェクトの表とゲストのメモリを貸す。
pub(super) fn calling<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Calling<'a> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Calling { objects: &mut d3d.objects, guest: Guest::new(env, process) }
}

/// クエリの Issue の借りる状態。
pub(super) fn issuing<'a>(ctx: &'a mut Ctx<'_, '_, D3d9>) -> Issuing<'a> {
    let clock = Clock { now: performance_count(ctx.now()), frequency: PERFORMANCE_FREQUENCY };
    Issuing { objects: &mut ctx.dll_mut().objects, clock }
}

/// 返事を作らない所で、core の関数の止まり方を `api` の止まり方にする。番地の例外は、番地を読み書きしない関数からは出ない。
pub(super) const fn ended(api: &'static str, halt: Halt) -> End {
    match halt {
        Halt::Refused(case) => End::Unsupported(Unsupported::Api { api, case }),
        Halt::Exhausted(resource) => End::Limit(resource),
        Halt::Broken(broken) => End::Broken(broken),
        Halt::Fault(_) => state("番地の例外を返せない所で番地を読み書きした"),
    }
}
