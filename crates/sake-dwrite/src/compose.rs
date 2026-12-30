//! 文字のレイアウトの組み立て ([`sake_dwrite_core::compose`]) を呼ぶ。

use super::Dwrite;
use super::api::works;
use super::collection::machine;
use super::first::Work;
use super::mapchars::{fallbacks, user_tongue};
use sake::end::End;
use sake::run::CodePage;
use sake::win::ctx::Ctx;
use sake::win::step::halted;
use sake_dwrite_core::justify::Page;
use sake_dwrite_core::layout::state::Layout;
use sake_dwrite_core::typeset::Setting;

pub(super) use sake_dwrite_core::compose::{Composed, JUSTIFIED, Placed};
use sake_dwrite_core::compose::conflicts;

/// レイアウト `layout` の行の寸法を求める。
///
/// # 契約
/// - 拒む: [`sake_dwrite_core::compose::composed`] の拒むもの
/// - 後: プロセスで初めて一対一に置けないレイアウトを置くなら最後のエラーを 0 にして、[`sake_dwrite_core::compose::composed`] の答え @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwfirstdraw::the_default_host_matches_windows)
pub(super) fn composed(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, layout: &Layout) -> Result<Result<Composed, u32>, End> {
    if sake_dwrite_core::compose::is_analysed(layout) && !conflicts(layout) {
        works(ctx, Work::Shaping)?;
    }
    let page = ctx.core().code_page;
    let setting = Setting {
        table: ctx.dll(),
        fallbacks: fallbacks(page),
        user: user_tongue(page),
        machine: machine(page),
        files: &ctx.under().system,
        page: page_of(page),
    };
    match sake_dwrite_core::compose::composed(&setting, layout) {
        Ok(composed) => Ok(composed),
        Err(halt) => match halted(api, ctx.at(), halt) {
            Ok(_) => Err(sake::win::state("レイアウトを組む途中でメモリに触れた")),
            Err(end) => Err(end),
        },
    }
}

/// ANSI コードページ `page` の機械の、両端揃えの地域。
///
/// # 契約
/// - 後: 同じ地域 @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub(super) const fn page_of(page: CodePage) -> Page {
    match page {
        CodePage::Western => Page::Western,
        CodePage::Japanese => Page::Japanese,
    }
}
