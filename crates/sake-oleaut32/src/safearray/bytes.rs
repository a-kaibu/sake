//! 文字列と写し合う、バイトの一次元の配列 ([`sake_oleaut32_core::safearray::bytes`])。

use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake_oleaut32_core::safearray::bytes;

use crate::Oleaut32;
use super::{Stop, lift};

/// バイトの配列 `array` の中身。
///
/// # 契約
/// - 拒む: [`bytes::contents`] の拒むもの
/// - 後: 全ての要素 @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Vec<u8>, Stop>)]
pub(crate) fn contents(ctx: &mut Ctx<'_, '_, Oleaut32>, array: u32) -> Result<Vec<u8>, Stop> {
    let done = bytes::contents(&mut ctx.calling(), Va::new(array));
    lift(ctx, done)
}

/// 中身が `contents` の、下限が 0 の新しいバイトの配列。
///
/// # 契約
/// - 拒む: [`bytes::make`] の拒むもの
/// - 後: SafeArrayCreate と同じ配列の番地 @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &[u8]) -> Result<u32, Stop>)]
pub(crate) fn make(ctx: &mut Ctx<'_, '_, Oleaut32>, contents: &[u8]) -> Result<u32, Stop> {
    let done = bytes::make(&mut ctx.calling(), contents);
    lift(ctx, done)
}
