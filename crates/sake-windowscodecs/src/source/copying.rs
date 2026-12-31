//! 源の画素をゲストへ写す。

use super::*;
use sake::win::step::{Guest, concluded};
use sake_windowscodecs_core::grid::Grid;
use sake_windowscodecs_core::source::pixels::laid as core_laid;

/// 読んだ行を、行の幅 `stride` の置き場 `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 行ごとに置き場に画素を書いた @test(sake::guests wicedge::the_default_host_matches_windows)
pub(crate) fn laid(ctx: &mut Ctx<'_, '_, Windowscodecs>, rows: &Rows, picture: (Format, u32), (out, stride): (Va, u32)) -> Result<(), Halt> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    let done = core_laid(&mut Guest::new(env, process), rows, picture, Grid { at: out.get(), stride });
    done.map_err(|halt| copied(ctx, halt))
}

/// 画素を書けずに止まる訳の答え。
///
/// # 契約
/// - 後: access violation は呼び出しの答え @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 例外を起こす
fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, halt: sake_winapi::step::Halt) -> Halt {
    match concluded(ctx, "IWICBitmapSource::CopyPixels", Err(halt)) {
        Ok(reply) => Halt::Answer(reply),
        Err(end) => Halt::End(end),
    }
}

/// `this` がゲストの作った源の上の物なら、方法 `call` の答え。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: [`foreign::answered`] の答え。他の物なら `None` @test(sake::guests wicguest::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, foreign::Call) -> Result<Option<Reply>, End>)]
pub(super) fn guest(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, call: foreign::Call) -> Result<Option<Reply>, End> {
    match foreign::answered(ctx, this, call) {
        Ok(reply) => Ok(reply),
        Err(Halt::Answer(reply)) => Ok(Some(reply)),
        Err(Halt::End(end)) => Err(end),
    }
}
