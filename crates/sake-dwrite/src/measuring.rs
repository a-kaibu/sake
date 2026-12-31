//! 寸法と描画の方法 ([`sake_dwrite_core::measuring`]) に、オブジェクトの表と機械の書体を貸し、頼みを運ぶ。

use core::fmt::Debug;

use super::Dwrite;
use super::api::{aimed, works};
use super::collection::machine;
use super::font::faced;
use super::held::dropped;
use super::first::Work;
use super::mapchars::{fallbacks, user_tongue};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::run::CodePage;
use sake_dwrite_core::justify::Page;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::measuring::{Got, Measurer, Passed, Want};
use sake_save::Save;

/// 描く方法の名前。
const API: &str = "IDWriteTextLayout::Draw";

/// 寸法と描画の方法に貸すオブジェクトの表と機械の表と呼び出し元のメモリ。
pub(super) fn measurer<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Measurer<'a> {
    let (process, page) = (ctx.process(), ctx.core().code_page);
    let (dwrite, under, _, env) = ctx.layers();
    Measurer { table: dwrite, fallbacks: fallbacks(page), user: user_tongue(page), machine: machine(page), files: &under.system, page: page_of(page), guest: Guest::new(env, process) }
}

impl Carry<Dwrite> for Want {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        match self {
            Self::Call { object, slot, args } => {
                let args = args.into_iter().map(|arg| match arg {
                    Passed::Value(value) => Arg::Value(value),
                    Passed::Block(block) => Arg::Block(block),
                });
                let (target, args) = match aimed(ctx, object, slot, args.collect())? {
                    Ok(aimed) => aimed,
                    Err(reply) => return Ok(Carried::Later(reply)),
                };
                Ok(Carried::Later(Reply::Call(Callback { target, args, then: keep.then() })))
            }
            Self::Shaping => {
                works(ctx, Work::Shaping)?;
                Ok(Carried::Now(Got::Done, keep))
            }
            Self::Face { factory, look } => Ok(Carried::Now(Got::Made(faced(ctx, API, factory, look)?), keep)),
            Self::Surface { size } => Ok(Carried::Now(Got::Made(ctx.surface_memory(size)?.get()), keep)),
            Self::Return { faces, shelf } => {
                for face in faces {
                    dropped(ctx, API, face)?;
                }
                ctx.free_pages(Va::new(shelf))?;
                Ok(Carried::Now(Got::Done, keep))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(result, contents) => Ok(Got::Returned { result, contents: contents.to_vec() }),
            Arrived::Woken(_) => Err(state("行の中のオブジェクトの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}

/// ANSI コードページ `page` の機械の、両端揃えの地域。
///
/// # 契約
/// - 後: 同じ地域 @test(sake::guests dwjustcl::the_default_host_matches_windows)
const fn page_of(page: CodePage) -> Page {
    match page {
        CodePage::Western => Page::Western,
        CodePage::Japanese => Page::Japanese,
    }
}
