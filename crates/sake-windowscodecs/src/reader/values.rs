//! メタデータの値を置くブロック。

use super::*;

/// `bytes` を新しいブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ E_OUTOFMEMORY
/// - 後: CoTaskMemFree で返せるブロックの番地 @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &[u8]) -> Result<u32, Halt>)]
pub(crate) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, bytes: &[u8]) -> Result<u32, Halt> {
    let size = u32::try_from(bytes.len()).map_err(|_| Refusal::OutOfMemory)?;
    let addr = ctx.heap_alloc_zeroed(size)?.ok_or(Refusal::OutOfMemory)?;
    if !bytes.is_empty() {
        write(ctx, Va::new(addr), bytes)?;
    }
    Ok(addr)
}

