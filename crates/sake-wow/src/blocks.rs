//! 大域ヒープの領域を取って返す。塊の表とセレクターは [`sake_win16_core::blocks`]。

use core::num::NonZeroU32;

use sake::end::End;
use sake::guest::PageLen;
use sake::win::ctx::Ctx;
use sake::win::kernel32::needs;
use sake::win::kernel32::vm::Origin;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16::global;
use sake_win16_core::blocks::{Moved, Room, Torn};

use crate::guest;

/// 表とセレクターが食い違っている。
const fn torn(Torn: Torn) -> End {
    state("大域ヒープの塊とセレクター")
}

/// 塊にする領域を取る。取れなければ `None`。
#[flux_rs::spec(fn(&mut Ctx<Win16>, NonZeroU32) -> Result<Option<Room>, End>)]
fn room(ctx: &mut Ctx<'_, '_, Win16>, size: NonZeroU32) -> Result<Option<Room>, End> {
    let Some(len) = PageLen::granules(size.get()) else { return Ok(None) };
    match needs::allocate(&mut ctx.base(), len, Origin::Virtual)? {
        Ok(base) => Ok(Some(Room { base, size })),
        Err(_) => Ok(None),
    }
}

/// 大域ヒープの塊を取る。答えはハンドル (取れなければ 0)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 動かせる塊のハンドルはセレクターの最下位を落とした値、固定の塊はセレクターそのもの。取れなければ 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, bool) -> Result<u32, End>)]
pub(crate) fn take(ctx: &mut Ctx<'_, '_, Win16>, size: u32, movable: bool) -> Result<u32, End> {
    let Some(size) = global::block_size(size) else { return Ok(0) };
    let Some(room) = room(ctx, size)? else { return Ok(0) };
    if let Some(handle) = ctx.dll_mut().running()?.global_place(room, movable).map_err(torn)? {
        return Ok(u32::from(handle));
    }
    needs::release(&mut ctx.base(), room.base)?;
    Ok(0)
}

/// 塊を返す。答えは成り立ったか。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 塊なら領域とセレクターを空けて真 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<bool, End>)]
pub(crate) fn drop(ctx: &mut Ctx<'_, '_, Win16>, handle: u32) -> Result<bool, End> {
    let Some(base) = ctx.dll_mut().running()?.global_remove(handle).map_err(torn)? else { return Ok(false) };
    needs::release(&mut ctx.base(), base)?;
    Ok(true)
}

/// 塊の大きさを変える。答えはハンドル (変えられなければ 0)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 中身を残して大きさを変え、同じハンドルを返す。変えられなければ塊は元のままで 0 @test(sake::win16 the_global_heap_hands_out_selectors)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, u32) -> Result<u32, End>)]
pub(crate) fn resize(ctx: &mut Ctx<'_, '_, Win16>, handle: u32, size: u32) -> Result<u32, End> {
    let Some(size) = global::block_size(size) else { return Ok(0) };
    let Some(old) = ctx.dll_mut().running()?.global.get(handle) else { return Ok(0) };
    let Some(room) = room(ctx, size)? else { return Ok(0) };
    let kept = guest::bytes(ctx, old.base, usize::try_from(old.size.min(size.get())).map_err(|_| state("塊の大きさ"))?)?;
    guest::put(ctx, room.base, &kept)?;
    let (unused, answer) = match ctx.dll_mut().running()?.global_move(handle, room).map_err(torn)? {
        Moved::From(base) => (base, handle),
        Moved::Refused => (room.base, 0),
    };
    needs::release(&mut ctx.base(), unused)?;
    Ok(answer)
}
