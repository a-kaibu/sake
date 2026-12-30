//! GDI+ のメモリの確保 (`GdipAlloc`・`GdipFree`)。
//!
//! Windows は GDI+ だけのヒープから確保し、GDI+ が終わるとヒープごと消す (残ったブロックを返すと落ちる)。渡したブロックを覚えておき、
//! 他のブロックを返す使い方を止める (guest/gdippen.golden)。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdiplus_core::block::calls::{Alloc, Free, State};

use crate::Gdiplus;

/// 確保の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> State<'a> {
    let gdiplus = ctx.dll_mut();
    State { running: gdiplus.running != 0, blocks: &mut gdiplus.blocks }
}

/// メモリの確保の関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipAlloc", narrow step(view) Alloc),
    api!(Gdiplus, "GdipFree", narrow step(view) Free),
];

/// 渡して返されていないブロックと、絵の画素のブロックを全て返す (GDI+ が終わるとき)。
///
/// # 契約
/// - 拒む: [`Ctx::return`] の拒むもの
/// - 後: 渡したブロックも画素のブロックも無い @test(sake::guests gdippen::the_default_host_matches_windows)
pub(super) fn free_all(ctx: &mut Ctx<'_, '_, Gdiplus>) -> Result<(), End> {
    while let Some(block) = ctx.dll_mut().blocks.pop_first() {
        ctx.heap_return(block, "GdipAlloc のブロック")?;
    }
    while let Some(block) = ctx.dll_mut().pixels.pop_first() {
        ctx.heap_return(block, "GdipAlloc のブロック")?;
    }
    Ok(())
}
