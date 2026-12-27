//! UUID の関数の表の行と、状態を借りるビューと、頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_rpcrt4_core::uuid::{self, Begin, Block, Clocked, CreateSequential, Fresh, FromStringA, Narrow, Printing, Release, StringFree, ToStringA, ToStringW, UuidCreate};
use sake_save::Save;

use crate::rpcrt4::Rpcrt4;

/// UUID と文字列の関数。文字列の変数に 32 ビットの番地を書くので、32 ビットのプログラムの呼び出しを扱う。
pub static APIS: [Api; 11] = [
    only_32_bit(api!(Rpcrt4, "RpcStringFreeA", step(bare) StringFree)),
    only_32_bit(api!(Rpcrt4, "RpcStringFreeW", step(bare) StringFree)),
    only_32_bit(api!(Rpcrt4, "UuidCreate", step(bare) UuidCreate)),
    only_32_bit(api!(Rpcrt4, "UuidCreateNil", pure(bare) uuid::uuid_create_nil)),
    only_32_bit(api!(Rpcrt4, "UuidCreateSequential", step(clocked) CreateSequential)),
    only_32_bit(api!(Rpcrt4, "UuidEqual", pure(bare) uuid::uuid_equal)),
    only_32_bit(api!(Rpcrt4, "UuidFromStringA", step(narrow) FromStringA)),
    only_32_bit(api!(Rpcrt4, "UuidFromStringW", pure(bare) uuid::uuid_from_string_w)),
    only_32_bit(api!(Rpcrt4, "UuidIsNil", pure(bare) uuid::uuid_is_nil)),
    only_32_bit(api!(Rpcrt4, "UuidToStringA", step(printing) ToStringA)),
    only_32_bit(api!(Rpcrt4, "UuidToStringW", step(printing) ToStringW)),
];

/// 32 ビットのプログラムの呼び出しだけを扱う行。
const fn only_32_bit(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}

/// ゲストのメモリだけ。
fn bare<'a>(ctx: &'a mut Ctx<'_, '_, Rpcrt4>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// [`CreateSequential`] が借りる状態。
fn clocked<'a>(ctx: &'a mut Ctx<'_, '_, Rpcrt4>) -> Clocked<'a> {
    let process = ctx.process();
    let (rpc, _, env) = ctx.parts();
    let now = env.host.wall().utc;
    Clocked { guest: Guest::new(env, process), uuids: &mut rpc.uuids, now }
}

/// [`FromStringA`] が借りる状態。
fn narrow<'a>(ctx: &'a mut Ctx<'_, '_, Rpcrt4>) -> Narrow<'a> {
    let process = ctx.process();
    let (rpc, core, env) = ctx.parts();
    Narrow { guest: Guest::new(env, process), uuids: &mut rpc.uuids, code_page: core.code_page }
}

/// [`ToStringA`] と [`ToStringW`] が借りる状態。
fn printing<'a>(ctx: &'a mut Ctx<'_, '_, Rpcrt4>) -> Printing<'a> {
    let process = ctx.process();
    let (rpc, _, env) = ctx.parts();
    Printing { guest: Guest::new(env, process), uuids: &mut rpc.uuids }
}

/// その場で済む頼みに、手続きの戻りが届いた。
const fn immediate<T>() -> Result<T, End> {
    Err(state("その場で済む頼みに、戻りが届いた"))
}

/// rpcrt4 の初期化が起きたら、最後のエラーを ERROR_ACCESS_DENIED にする。
fn began(ctx: &mut Ctx<'_, '_, Rpcrt4>, first: bool) -> Result<(), End> {
    if first { ctx.set_last_error(WinError::ACCESS_DENIED) } else { Ok(()) }
}

impl Carry<Rpcrt4> for Begin {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Rpcrt4>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        began(ctx, self.first)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        immediate()
    }
}

impl Carry<Rpcrt4> for Block {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Rpcrt4>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        began(ctx, self.first)?;
        let block = ctx.heap_alloc(self.size)?;
        Ok(Carried::Now(block, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        immediate()
    }
}

impl Carry<Rpcrt4> for Release {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Rpcrt4>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let freed = ctx.heap_free(self.block);
        Ok(Carried::Now(freed, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        immediate()
    }
}

impl Carry<Rpcrt4> for Fresh {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Rpcrt4>, keep: Keep<N>) -> Result<Carried<[u8; 16], N>, End> {
        began(ctx, self.first)?;
        let (windows, _) = ctx.whole();
        Ok(Carried::Now(windows.next_guid(), keep))
    }

    fn received(_: Arrived<'_>) -> Result<[u8; 16], End> {
        immediate()
    }
}
