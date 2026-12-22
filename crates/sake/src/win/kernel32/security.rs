//! 作る関数 (CreateDirectoryA・CreateThread など) のセキュリティ属性 (SECURITY_ATTRIBUTES) の確かめ。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// ディレクトリを作る関数のセキュリティ属性 `security` (SECURITY_ATTRIBUTES の番地) を確かめる。記述子の無い属性は
/// 長さと継ぐ旗に依らず NULL と同じ (ディレクトリはハンドルを返さないので継ぐ旗は効かない、guest/secdir.golden)。
///
/// # 契約
/// - 拒む: 記述子のある属性 (Windows で測っていない)、記述子の欄を読めない属性は `Unsupported`
/// - 後: NULL か記述子の無い属性なら `Ok(())` @test(sake::guests secdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述子の欄を読む途中で止まる
///
/// 篩型で絞らない: ゲストの番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
pub(super) fn plain_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: u32) -> Result<(), End> {
    let Some(field) = descriptor_field(security) else { return Ok(()) };
    let mut descriptor = [0; 4];
    abi::read_into(ctx.process(), ctx.env(), Va::new(field), &mut descriptor).or_unsupported(api, Kernel32Case::UnreadableSecurityAttributes)?;
    if !plain_descriptor(descriptor) {
        return Err(unsupported(api, Kernel32Case::SecurityDescriptorGiven));
    }
    Ok(())
}

/// セキュリティ属性 `security` の記述子の欄 (lpSecurityDescriptor、先頭から 4 バイト目) の番地。
///
/// # 契約
/// - 拒む: NULL の属性なら `None`
/// - 後: 属性の番地 + 4 (2^32 で回る) @kani(directory_security_fields)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
#[flux_rs::sig(fn(u32) -> Option<u32>)]
const fn descriptor_field(security: u32) -> Option<u32> {
    match security {
        0 => None,
        given => Some(given.wrapping_add(4)),
    }
}

/// 記述子の欄のバイト `descriptor` が NULL の記述子か。
///
/// # 契約
/// - 後: 4 バイトが全て 0 のときだけ真 @kani(directory_security_fields)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::sig(fn([u8; 4]) -> bool)]
const fn plain_descriptor(descriptor: [u8; 4]) -> bool {
    u32::from_le_bytes(descriptor) == 0
}

#[cfg(kani)]
mod proofs;
