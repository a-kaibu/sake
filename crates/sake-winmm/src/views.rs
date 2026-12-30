//! 新しい書き方の処理に貸すもの ([`sake_winmm_core`])。

use sake::run::Speakers;
use sake::win::ctx::Ctx;

use super::Winmm;

/// ゲストのメモリだけを借りる関数のビュー。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> sake::win::step::Guest<'a> {
    let process = ctx.process();
    sake::win::step::Guest::new(ctx.env(), process)
}

/// 何も借りない関数のビュー。
pub(super) const fn stateless(_: &mut Ctx<'_, '_, Winmm>) {}

/// ゲストのメモリと、winmm の状態と、仮想の音の装置があるか。
pub(super) fn sounding<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> (sake::win::step::Guest<'a>, &'a mut Winmm, bool) {
    let process = ctx.process();
    let (winmm, core, env) = ctx.parts();
    let speakers = matches!(core.speakers, Speakers::Virtual);
    (sake::win::step::Guest::new(env, process), winmm, speakers)
}
