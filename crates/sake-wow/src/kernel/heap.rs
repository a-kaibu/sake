//! KERNEL の局所ヒープと大域ヒープの関数。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_num::{Absent, OrAbsent as _};
use sake_win16::far::FarPointer;
use sake_win16::heap::{Unknown, Wanted};
use sake_win16_core::local::Settled;

use crate::gate::{Call16, Reply16};
use crate::{blocks, guest};

/// 動かせる塊 (`LMEM_MOVEABLE`・`GMEM_MOVEABLE`)
const MOVEABLE: u32 = 0x0002;
/// 0 で埋める (`LMEM_ZEROINIT`・`GMEM_ZEROINIT`)
const ZEROINIT: u32 = 0x0040;
/// 大きさは変えず、旗だけを変える (`LMEM_MODIFY`・`GMEM_MODIFY`)
const MODIFY: u32 = 0x0080;

/// 自動データの位置 `at` へ書く。
///
/// # 契約
/// - 拒む: 自動データの外か書けなければ `End`
/// - 後: 自動データの位置 `at` から `bytes` が並ぶ @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u16, &[u8]) -> Result<(), End>)]
fn near(ctx: &mut Ctx<'_, '_, Win16>, at: u16, bytes: &[u8]) -> Result<(), End> {
    let at = near_at(ctx, at)?;
    guest::put(ctx, at, bytes)
}

/// 自動データの位置 `offset` の番地。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u16) -> Result<Va, End>)]
fn near_at(ctx: &mut Ctx<'_, '_, Win16>, offset: u16) -> Result<Va, End> {
    let selector = guest::task(ctx)?.data;
    guest::linear(ctx, FarPointer { selector, offset }.to_u32())
}

/// 同じ値。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `End`
/// - 後: 同じ値 @test(sake::win16 the_local_heap_keeps_its_bytes)
fn half(value: u32) -> Result<u16, End> {
    u16::try_from(value).map_err(|_| state("16 ビットの引数"))
}

/// 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊のハンドル。動かせる塊はハンドルの指す欄に塊の位置を書く。取れなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_alloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    let movable = flags & MOVEABLE != 0;
    let size = half(size)?;
    let heap = &mut guest::task(ctx)?.heap;
    let Ok(handle) = (if movable { heap.movable(size) } else { heap.fixed(size) }) else { return Ok(Reply16::Return(0)) };
    let at = heap.find(handle).map_err(|_| state("取ったばかりの局所ヒープの塊"))?.at;
    if movable {
        near(ctx, handle, &at.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    if let Some(at) = at
        && flags & ZEROINIT != 0
    {
        near(ctx, at, &vec![0; usize::from(size)])?;
    }
    Ok(Reply16::Return(u32::from(handle)))
}

/// 中身を残して大きさを変えたハンドル。変えられなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 中身を残して大きさを変えたハンドル。変えられなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_realloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 {
        return Ok(Reply16::Return(handle));
    }
    let size = half(size)?;
    let task = guest::task(ctx)?;
    let Ok(Ok(resized)) = task.heap.resize(half(handle)?, Wanted { size, moveable: flags & MOVEABLE != 0 }) else { return Ok(Reply16::Return(0)) };
    let Settled { copy, entry, cleared } = Settled::of(resized, flags & ZEROINIT != 0);
    if let Some((old, new)) = copy {
        let from = near_at(ctx, old.at)?;
        let bytes = guest::bytes(ctx, from, usize::from(old.len))?;
        near(ctx, new, &bytes)?;
    }
    if let Some((field, at)) = entry {
        near(ctx, field, &at.to_le_bytes())?;
    }
    if let Some(cleared) = cleared {
        near(ctx, cleared.at, &vec![0; usize::from(cleared.len)])?;
    }
    Ok(Reply16::Return(u32::from(resized.handle)))
}

/// 返せれば 0、塊でなければ渡された値。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡された値 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_free(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let freed = guest::task(ctx)?.heap.free(handle).is_ok();
    Ok(Reply16::Return(if freed { 0 } else { u32::from(handle) }))
}

/// 塊の位置。塊でないか捨てた塊なら 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の位置。塊でないか捨てた塊なら 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    let found = guest::task(ctx)?.heap.lock(handle);
    Ok(Reply16::Return(match found {
        Ok(found) => found.at.map(u32::from).absent(Absent::Empty, 0),
        Err(Unknown) => 0,
    }))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_unlock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match guest::task(ctx)?.heap.unlock(handle) {
        Ok(locks) => u32::from(locks),
        Err(Unknown) => 0,
    }))
}

/// 求められた大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 求められた大きさ。塊でなければ 0 @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn local_size(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = half(call.only()?)?;
    Ok(Reply16::Return(match guest::task(ctx)?.heap.find(handle) {
        Ok(found) => u32::from(found.size),
        Err(Unknown) => 0,
    }))
}

/// [`Windows::global_take`] の答え。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_take`] の答え @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_alloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [flags, size] = call.args[..] else { return Err(state("引数の数")) };
    blocks::take(ctx, size, flags & MOVEABLE != 0).map(Reply16::Return)
}

/// [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: [`Windows::global_resize`] の答え。旗だけを変えるなら渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_realloc(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let [handle, size, flags] = call.args[..] else { return Err(state("引数の数")) };
    if flags & MODIFY != 0 { return Ok(Reply16::Return(handle)) }
    blocks::resize(ctx, handle, size).map(Reply16::Return)
}

/// 返せれば 0、塊でなければ渡されたハンドル。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 返せれば 0、塊でなければ渡されたハンドル @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_free(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(if blocks::drop(ctx, handle)? { 0 } else { handle }))
}

/// 塊の頭の far ポインター。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の頭の far ポインター。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.lock(handle).absent(Absent::NotFound, 0)))
}

/// 残りの錠の数。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 残りの錠の数 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_unlock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.unlock(handle).map(u32::from).absent(Absent::NotFound, 0)))
}

/// 塊の大きさ。塊でなければ 0。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 塊の大きさ。塊でなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn global_size(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let handle = call.only()?;
    Ok(Reply16::Return(ctx.dll_mut().running()?.global.get(handle).map(|piece| piece.size).absent(Absent::NotFound, 0)))
}

/// 保護モードではセグメントは動いてもセレクターが変わらないので、錠は渡したセグメントを返すだけ (0xFFFF は自動データ)。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: 渡されたセグメント (0xFFFF は自動データ) @test(sake::win16 the_local_heap_keeps_its_bytes)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16) -> Result<Reply16, End>)]
pub(super) fn segment_lock(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16) -> Result<Reply16, End> {
    let value = call.only()?;
    Ok(Reply16::Return(if value == 0xFFFF { u32::from(guest::task(ctx)?.data) } else { value }))
}
