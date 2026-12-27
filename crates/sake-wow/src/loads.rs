//! 資源を大域ヒープの塊に読み込む (FindResource・LoadResource・LockResource・FreeResource)。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16_core::resources::{self, Block, Freed};

use crate::blocks;
use crate::gate::{Call16, Reply16};
use crate::guest;

/// 資源を読み込んだ塊のハンドル。読み込んでいれば同じ塊で、返す回数が増える。取れなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、FindResource の答えでない HRSRC か、kome の失敗なら `End`
/// - 後: ファイルのままの中身を写した動かせる塊 @test(sake::win16gui resources_are_loaded_into_global_blocks)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn load(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [_, info] = call.args[..] else { return Err(state("引数の数")) };
    let base = ctx.core().image_base();
    let rva = resources::place(base, guest::wide(ctx, info)?).ok_or(state("資源の番地"))?;
    let resources = &mut ctx.dll_mut().running()?.resources;
    if let Some(handle) = resources.again(rva) {
        return Ok(Reply16::Return(handle));
    }
    let stored = resources.stored(rva).ok_or(state("FindResource の答えでない資源"))?;
    let handle = blocks::take(ctx, stored.len, true)?;
    if handle == 0 {
        return Ok(Reply16::Return(0));
    }
    let contents = guest::bytes(ctx, stored.at(base), usize::try_from(stored.len).map_err(|_| state("資源の長さ"))?)?;
    let system = ctx.dll_mut().running()?;
    let to: Va = system.global.get(handle).ok_or(state("取ったばかりの塊"))?.base;
    system.resources.placed(rva, Block(handle));
    guest::put(ctx, to, &contents)?;
    Ok(Reply16::Return(handle))
}

/// 読み込んだ資源を返す。答えは返せれば 0、読み込んだ資源でなければ渡されたハンドル。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 返していない回数を減らし、無くなれば塊を空ける @test(sake::win16gui resources_are_loaded_into_global_blocks)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(crate) fn free(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    match ctx.dll_mut().running()?.resources.free(handle) {
        Freed::Unknown => return Ok(Reply16::Return(handle)),
        Freed::Used => {}
        Freed::Gone => {
            blocks::drop(ctx, handle)?;
        }
    }
    Ok(Reply16::Return(0))
}
