//! bcryptprimitives の `ProcessPrng`。処理は [`sake_advapi32_core::prng`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::prng::{Handed, Prng, process_prng};
use sake_save::Save;

/// bcryptprimitives の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Bcryptprimitives {
    /// 今までに渡した乱数。
    handed: Handed,
}

sake::win::leaf::leaf!(Bcryptprimitives, Bcryptprimitives);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 1] = [api!(Bcryptprimitives, "ProcessPrng", pure(prng) process_prng)];

impl sake::win::ctx::SetsLastError for Bcryptprimitives {}

/// 渡した乱数の数と、呼んだプログラムのメモリ。
fn prng<'a>(ctx: &'a mut Ctx<'_, '_, Bcryptprimitives>) -> Prng<'a> {
    let process = ctx.process();
    let (state, _, _, env) = ctx.layers();
    Prng { guest: Guest::new(env, process), handed: &mut state.handed }
}
