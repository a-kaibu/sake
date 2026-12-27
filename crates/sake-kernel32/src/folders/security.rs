//! ディレクトリかスレッドを作る関数の SECURITY_ATTRIBUTES (guest/secdir.c)。

use sake::win::cases::Kernel32Case;
use sake::win::abi;
use sake::win::abi::Guest;
use sake::win::api::unsupported;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::SecurityIn;
use sake::win::word::Word;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;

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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, SecurityIn) -> Result<(), End>)]
pub(crate) fn plain_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: SecurityIn) -> Result<(), End> {
    let Some((field, len)) = descriptor_field(security.at().get(), security.width()) else { return Ok(()) };
    let mut descriptor = [0; 8];
    let Some(read) = descriptor.get_mut(..len) else { return Err(unsupported(api, Kernel32Case::UnreadableSecurityAttributes)) };
    abi::read_into(ctx.process(), ctx.env(), Va::new(field), read).or_unsupported(api, Kernel32Case::UnreadableSecurityAttributes)?;
    if !plain_descriptor(descriptor) {
        return Err(unsupported(api, Kernel32Case::SecurityDescriptorGiven));
    }
    Ok(())
}

/// 幅 `width` のセキュリティ属性 `security` の記述子の欄 (lpSecurityDescriptor) の番地と長さ。
///
/// # 契約
/// - 拒む: NULL の属性なら `None`
/// - 後: 32 ビットは属性の番地 + 4 の 4 バイト、x64 は + 8 の 8 バイト (番地は 2^32 で回る) @kani(directory_security_fields)
pub(super) const fn descriptor_field(security: u32, width: Word) -> Option<(u32, usize)> {
    match (security, width) {
        (0, _) => None,
        (given, Word::Narrow) => Some((given.wrapping_add(4), 4)),
        (given, Word::Wide) => Some((given.wrapping_add(8), 8)),
    }
}

/// 記述子の欄のバイト `descriptor` (短い欄の残りは 0) が NULL の記述子か。
///
/// # 契約
/// - 後: 全て 0 のときだけ真 @kani(directory_security_fields)
pub(super) const fn plain_descriptor(descriptor: [u8; 8]) -> bool {
    u64::from_le_bytes(descriptor) == 0
}
