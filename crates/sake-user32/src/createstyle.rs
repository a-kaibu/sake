//! WM_NCCREATE・WM_CREATE の CREATESTRUCT の様式。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;

use crate::User;

/// CREATESTRUCT `structure` の様式 (32 ビット)。
///
/// # 契約
/// - 後: 様式。読めなければ access violation の答え @test(sake::guests toolbar::the_default_host_matches_windows) @test(sake::guests qlieconf6::the_default_host_matches_windows)
pub fn read(ctx: &mut Ctx<'_, '_, User>, structure: u32) -> Result<Result<u32, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 12]>(Va::new(structure))?.map(|[_, _, _, _, _, _, _, _, style, _, _, _]| style))
}
