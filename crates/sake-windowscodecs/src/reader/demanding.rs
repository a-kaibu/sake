//! まだ読んでいない塊を読むための頼み (順番は [`sake_windowscodecs_core::metadata::fetching`])。

use sake::end::End;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::Arrived;
use sake_winapi::invoke::Returned;
use sake_windowscodecs_core::metadata::fetching::{Delivered, Demand};

use crate::Windowscodecs;
use crate::foreign::passed;
use crate::incoming::taken;
use crate::objects::Halt;

/// 頼みの済み方か、呼ぶ方法。
pub(crate) enum Met {
    /// その場で済んだ。
    Now(Delivered),
    /// 流れの方法を呼ぶ。
    Call {
        /// 呼ぶ番地。
        target: u32,
        /// 引数。
        args: Vec<Arg>,
    },
}

/// 頼み `demand` を運ぶ。流れの方法は呼ぶ方法にして返し、呼び手が続きを積む。
///
/// # 契約
/// - 拒む: 置き場を読めなければ access violation の答え
/// - 後: 済み方か呼び出し @test(sake::guests wicgifdemand::the_default_host_matches_windows)
pub(crate) fn met(ctx: &mut Ctx<'_, '_, Windowscodecs>, demand: Demand) -> Result<Met, Halt> {
    Ok(match demand {
        Demand::Alloc(len) => Met::Now(Delivered::Block(ctx.heap_alloc_zeroed(len)?)),
        Demand::Take { block, count } => Met::Now(Delivered::Taken(taken(ctx, block, count)?)),
        Demand::Call(invoke) => Met::Call { target: invoke.target, args: passed(invoke.args) },
    })
}

/// 呼んだ方法の戻り。
///
/// # 契約
/// - 拒む: ほかの知らせは `End`
/// - 後: 戻りの値とブロック @test(sake::guests wicgifdemand::the_default_host_matches_windows)
pub(crate) fn delivered(arrived: Arrived<'_>) -> Result<Delivered, End> {
    match arrived {
        Arrived::Returned(value, blocks) => Ok(Delivered::Returned(Returned { value, blocks: blocks.to_vec() })),
        Arrived::Long(..) | Arrived::Woken(_) => Err(state("流れの方法の戻りでない知らせ")),
    }
}
