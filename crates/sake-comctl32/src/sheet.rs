//! プロパティシートのページの表、頼みの運び方 ([`sake_comctl32_core::sheet::calls`])、開いているシートが使う口。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as GuestAbi};
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep, halted};
use sake_comctl32_core::sheet::calls::{CreatePage, DestroyPage, Pages, Request, Told, forget, release_call};
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Returned};

use crate::Comctl32;
use crate::cases::Comctl32Case;

/// プロパティシートのページの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "CreatePropertySheetPage", narrow step(pages) CreatePage::<false>),
    api!(Comctl32, "CreatePropertySheetPageA", narrow step(pages) CreatePage::<false>),
    api!(Comctl32, "CreatePropertySheetPageW", narrow step(pages) CreatePage::<true>),
    api!(Comctl32, "DestroyPropertySheetPage", narrow step(pages) DestroyPage),
];

/// 写しの前の、ページの見出しの長さ (ハンドルは見出しの番地)。
const PAGE_HEAD: u32 = 8;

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

/// 閉じるシートの持つ、写しが `copy` のページを壊す。呼び返しがあれば `PSPCB_RELEASE` を呼んで `then` を続ける。
///
/// # 契約
/// - 拒む: [`release_call`] の拒むもの
/// - 後: `PSPCB_RELEASE` の呼び返し。戻った後の片付けは [`released`] に写しの 8 バイト前のハンドルを渡す @test(sake::guests sheetone::the_default_host_matches_windows)
pub(crate) fn release_of(ctx: &mut Ctx<'_, '_, Comctl32>, copy: u32, then: Then) -> Result<Reply, End> {
    let at = ctx.at();
    let invoke = match release_call(pages(ctx), copy) {
        Ok(invoke) => invoke,
        Err(halt) => return halted("PropertySheetA", at, halt),
    };
    let args = invoke.args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Ok(Arg::Value(value)),
        Argument::LongPtr(_) | Argument::Block(_) => Err(state("ページの呼び返しの引数の形")),
    });
    Ok(Reply::Call(Callback { target: invoke.target, args: args.collect::<Result<_, _>>()?, then }))
}

/// `PSPCB_RELEASE` の呼び返しが戻った後の、ページ `page` の片付け。
///
/// # 契約
/// - 拒む: [`forget`] の拒むもの
/// - 後: 親の数を 1 引き、写しと文字列を返して TRUE。最後のエラーは変えない @test(sake::guests sheetone::the_default_host_matches_windows)
pub(crate) fn released(ctx: &mut Ctx<'_, '_, Comctl32>, page: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let blocks = match forget(pages(ctx), page) {
        Ok(blocks) => blocks,
        Err(halt) => return halted("DestroyPropertySheetPage", at, halt),
    };
    for block in blocks.into_iter().rev() {
        ctx.heap_return(block, "プロパティシートのページのブロック")?;
    }
    Ok(Reply::Return(TRUE))
}

/// ハンドル `page` のページが CreatePropertySheetPageW のものか。
///
/// # 契約
/// - 拒む: 作ったページでなければ `None`
/// - 後: W で作ったページなら真 @test(sake::guests sheetwide::the_default_host_matches_windows)
pub(crate) fn wide_of(ctx: &Ctx<'_, '_, Comctl32>, page: u32) -> Option<bool> {
    ctx.dll().pages.get(&page).map(|page| page.kept.is_none())
}

/// ハンドル `page` のページの写し (PROPSHEETPAGE) の番地。
///
/// # 契約
/// - 拒む: 作ったページでなければ `None`
/// - 後: 写しの番地 @test(sake::guests sheetpage::the_default_host_matches_windows)
pub(crate) fn copy_of(ctx: &Ctx<'_, '_, Comctl32>, page: u32) -> Option<u32> {
    ctx.dll().pages.contains_key(&page).then(|| page.wrapping_add(PAGE_HEAD))
}

/// 写し `copy` のページのハンドル。
pub(crate) const fn handle_of(copy: u32) -> u32 {
    copy.wrapping_sub(PAGE_HEAD)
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
