//! 他の DLL が持つ SHCreateMemStream の流れ (GDI+ の流れからの絵の読み込みと、絵の破棄)。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::ended;
use sake_shlwapi_core::memstream::held::{self, Dropped};
use sake_shlwapi_core::memstream::resize::{self, Resized, Write};
use sake_shlwapi_core::memstream::want::{Got, Want};
use sake_winapi::args::ComObject;
use sake_winapi::step::{Operation, Step};

use crate::{Shlwapi, heap, needs};

/// 流れ `this` の位置。SHCreateMemStream の流れでなければ `None`。
///
/// # 契約
/// - 後: 流れの位置 @test(sake::guests gdipms::the_default_host_matches_windows)
///
/// # Errors
///
/// 流れの記録が壊れていれば `End`。
pub fn position(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject) -> Result<Option<u32>, End> {
    needs::streams(ctx).streams.position_of(this).map_err(|halt| ended(api, halt))
}

/// 流れ `this` の位置を `position` にする。
///
/// # Errors
///
/// SHCreateMemStream の流れでなければ `End`。
pub fn seek(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject, position: u32) -> Result<(), End> {
    needs::streams(ctx).streams.move_to(this, position).map_err(|halt| ended(api, halt))
}

/// 流れ `this` の位置から終わりまでを読む。
///
/// # Errors
///
/// SHCreateMemStream の流れでないか、中身を読めなければ `End`。
pub fn rest(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject) -> Result<Vec<u8>, End> {
    held::rest(needs::streams(ctx), this).map_err(|halt| ended(api, halt))
}

/// 流れ `this` の今の位置に `bytes` を書き、位置を進める。
///
/// # 契約
/// - 後: 流れの IStream::Write と同じ @test(sake::guests gdipsts::the_default_host_matches_windows)
///
/// # Errors
///
/// SHCreateMemStream の流れでないか、ブロックを取れなければ `End`。
pub fn write(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject, bytes: Vec<u8>) -> Result<(), End> {
    let mut step = resize::put(needs::streams(ctx), this, bytes).map_err(|halt| ended(api, halt))?;
    while let Step::Ask(want, next) = step {
        let Want::Heap(wanted) = want else { return Err(state("流れへの書き込みがヒープでない頼みを出した")) };
        let got = Got::Address(heap::served(ctx, wanted)?);
        step = Resized::<Write>::resume(needs::streams(ctx), next, got).map_err(|halt| ended(api, halt))?;
    }
    Ok(())
}

/// 流れ `this` の参照を一つ増やす。
///
/// # Errors
///
/// SHCreateMemStream の流れでなければ `End`。
pub fn retain(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject) -> Result<(), End> {
    needs::streams(ctx).streams.retain(this).map_err(|halt| ended(api, halt))
}

/// 流れ `this` の参照を一つ減らし、0 になれば流れとブロックを返す。
///
/// # Errors
///
/// SHCreateMemStream の流れでないか、返せなければ `End`。
pub fn release(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: ComObject) -> Result<(), End> {
    match needs::streams(ctx).streams.let_go(this).map_err(|halt| ended(api, halt))? {
        Dropped::Kept(_) => Ok(()),
        Dropped::Stream => ctx.free_com_object(this.0),
        Dropped::Content(block) => {
            ctx.heap_return(block, "shlwapi の持つブロック")?;
            ctx.free_com_object(this.0)
        }
    }
}
