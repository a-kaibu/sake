//! 新しい書き方の処理に貸すもの ([`sake_winmm_core`])。

use sake::win::ctx::Ctx;

use super::Winmm;

/// ゲストのメモリだけを借りる関数のビュー。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> sake::win::step::Guest<'a> {
    let process = ctx.process();
    sake::win::step::Guest::new(ctx.env(), process)
}

/// 何も借りない関数のビュー。
pub(super) const fn stateless(_: &mut Ctx<'_, '_, Winmm>) {}
