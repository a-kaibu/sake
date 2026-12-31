//! フィルタグラフの純粋な形の方法が借りる状態。

use sake_quartz_core::controls::View;
use sake_quartz_core::movie;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::Quartz;

/// フィルタグラフの方法の借りる状態。
pub(crate) fn controls<'a>(ctx: &'a mut Ctx<'_, '_, Quartz>) -> View<'a> {
    let process = ctx.process();
    let now = ctx.now();
    let (quartz, _, env) = ctx.parts();
    View { guest: Guest::new(env, process), now, graphs: &mut quartz.graphs, songs: &mut quartz.songs, notices: &mut quartz.notices, services: &mut quartz.services }
}

/// 動画の復号の口の借りる状態。
pub(crate) fn movies<'a>(ctx: &'a mut Ctx<'_, '_, Quartz>) -> movie::View<'a> {
    let process = ctx.process();
    let (quartz, _, env) = ctx.parts();
    movie::View { guest: Guest::new(env, process), movies: &mut quartz.movies }
}
