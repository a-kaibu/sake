//! プロパティシートのページの表と、頼みの運び方 ([`sake_comctl32_core::sheet::calls`])。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest as GuestAbi};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::sheet::calls::{CreatePage, DestroyPage, Pages, Request, Told};
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Invoke, Returned};

use crate::Comctl32;
use crate::cases::Comctl32Case;

/// プロパティシートのページの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "CreatePropertySheetPage", narrow step(pages) CreatePage::<false>),
    api!(Comctl32, "CreatePropertySheetPageA", narrow step(pages) CreatePage::<false>),
    api!(Comctl32, "CreatePropertySheetPageW", narrow step(pages) CreatePage::<true>),
    api!(Comctl32, "DestroyPropertySheetPage", narrow step(pages) DestroyPage),
];

/// ページの関数の借りるもの。
fn pages<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> Pages<'a> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    Pages { guest: Guest::new(env, process), pages: &mut dll.pages }
}

impl Carry<Comctl32> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        Ok(match self {
            Request::Allocate(allocate) => match allocate.carry(ctx, keep)? {
                Carried::Now(blocks, keep) => Carried::Now(Told::Blocks(blocks), keep),
                Carried::Later(reply) => Carried::Later(reply),
            },
            Request::Release(release) => match release.carry(ctx, keep)? {
                Carried::Now(freed, keep) => Carried::Now(Told::Released(freed), keep),
                Carried::Later(reply) => Carried::Later(reply),
            },
            Request::Call(invoke) => match invoke.carry(ctx, keep)? {
                Carried::Later(reply) => Carried::Later(reply),
                Carried::Now(..) => return Err(state("ゲストの関数を呼ぶ頼みがその場で済んだ")),
            },
        })
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        <Invoke as Carry<Comctl32>>::received(arrived).map(|returned: Returned| Told::Returned(returned))
    }
}

/// `bytes` の写しのヒープのブロック。
///
/// # 契約
/// - 拒む: 取れないヒープは `Unsupported`。kome の失敗は `End`
/// - 後: `bytes` を書いた新しいブロックの番地 @test(sake::guests sheetone::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &[u8]) -> Result<u32, End>)]
pub(crate) fn block_of(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bytes: &[u8]) -> Result<u32, End> {
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Comctl32Case::OutOfHeap))?;
    let block = ctx.heap_alloc(size)?.ok_or(unsupported(api, Comctl32Case::OutOfHeap))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Comctl32Case::OutOfHeap)?;
    Ok(block)
}
