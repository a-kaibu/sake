//! 比べる値の読み方と綴り方。処理は [`sake_oleaut32_core::variant`]。

use sake::guest::Va;
use sake::run::CodePage;
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake_oleaut32_core::change::{Asked, Content};
use sake_oleaut32_core::safearray::Fail;
use sake_oleaut32_core::variant::{self as value, Stored};
use sake_variant::Refused;
use sake_variant::locale::Locale;

use crate::Oleaut32;
use crate::answer::{Stop, failed, lift};
use crate::needs::guest;

/// 変えられない理由を、API の途中の答えにする。
pub(crate) trait Stops {
    /// API `api` の途中の答え。
    fn stop(self, api: &'static str) -> Stop;
}

impl Stops for Refused {
    fn stop(self, api: &'static str) -> Stop {
        match value::refused(self) {
            Fail::Code(code) => failed(code),
            Fail::Halt(halt) => Stop::End(ended(api, halt)),
        }
    }
}

/// 番地 `at` の VARIANT ([`Stored::read`])。
///
/// # 契約
/// - 後: 種類と中身 @test(sake::guests varcmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Stored, Stop>)]
pub(crate) fn stored(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<Stored, Stop> {
    let read = Stored::read(&mut guest(ctx), Va::new(at));
    lift(ctx, "VARIANT", read.map_err(Fail::Halt))
}

/// 数か文字列 `content` を、数か文字列にした VARIANT の四語 ([`value::plain`])。
///
/// # 契約
/// - 後: 変えた値 @test(sake::guests varcmphard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
pub(crate) fn plain(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    let done = value::plain(&mut crate::speaking(ctx), content, kind, asked);
    lift(ctx, api, done)
}

/// プロセスのコードページのロケール。
///
/// # 契約
/// - 後: 日本語のコードページなら日本語、西欧なら英語 @test(sake::guests varcmphard::the_default_host_matches_windows)
pub(crate) const fn default_locale(ctx: &Ctx<'_, '_, Oleaut32>) -> Locale {
    match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    }
}
