//! 代わりの書体を探すのに使う、機械の表を借りる。

use super::super::collection::usual_families;
use super::super::Dwrite;
use super::super::cases::DwriteCase;
use super::{API, machine};
use sake::run::CodePage;
use sake::win::ctx::Ctx;
use sake_dwrite_core::fallback::Halt;
use sake_dwrite_core::fallback::Tongue;
use sake_dwrite_core::fallback::covering::{Cover, Lookup, Wish, covering as covered};

/// [`covered`] を、この機械の表と書体のファイルと、工場 `factory` のいつもの集まりの家族で。
///
/// # 契約
/// - 拒む: [`covered`] の止まる理由と、工場でないポインタ
/// - 後: [`covered`] の答え @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
pub(crate) fn covering(ctx: &Ctx<'_, '_, Dwrite>, factory: u32, wish: Wish<'_>) -> Result<Option<(usize, Cover)>, Halt> {
    let rows = usual_families(ctx, API, factory).map_err(|_| Halt::Stop(sake::win::step::Halt::Refused(DwriteCase::NotObject.into())))?;
    covered(Lookup { tables: machine(ctx.core().code_page), files: &ctx.under().system, rows }, wish)
}

/// 利用者の地域の言語。
///
/// # 契約
/// - 後: 機械の ANSI コードページの言語 @test(sake::guests dwfall::the_default_host_matches_windows)
pub(crate) const fn user_tongue(page: CodePage) -> Tongue {
    match page {
        CodePage::Western => Tongue::Other,
        CodePage::Japanese => Tongue::Japanese,
    }
}
