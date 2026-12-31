//! 源の行を作る。たどり方と計算は core の [`sake_windowscodecs_core::source::rows`] で、ここはビットマップと絵の画素を読む。

use super::*;
pub(crate) use sake_windowscodecs_core::source::pixels::row_len;
pub(crate) use sake_windowscodecs_core::source::rows::Rows;
use sake_windowscodecs_core::source::Objects;
use sake_windowscodecs_core::source::rows::{self as walk, Pictures, Stopped};

/// 呼んでいる方法の名前を持つ、画素を持つ物。
struct Reads<'a, 'b, 'c> {
    /// 実行の文脈。
    ctx: &'a mut Ctx<'b, 'c, Windowscodecs>,
    /// 呼んでいる方法。
    api: &'static str,
}

impl Pictures for Reads<'_, '_, '_> {
    type Error = Halt;

    fn objects(&mut self) -> &mut Objects {
        &mut self.ctx.dll_mut().objects
    }

    fn bitmap(&mut self, this: u32, rect: Rect) -> Result<Rows, Halt> {
        bitmap::rows(self.ctx, self.api, this, rect)
    }

    fn frame(&mut self, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Halt> {
        frame::rows(self.ctx, self.api, this, rect, shrink)
    }
}

/// 源の矩形の画素を読む。
///
/// # 契約
/// - 前: `rect` は源の大きさに収まる空でない矩形 @caller
/// - 拒む: core の [`walk::rows`] の拒むもの
/// - 後: core の [`walk::rows`] の画素 @test(sake::guests wicweave::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(crate) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    match walk::rows(&mut Reads { ctx, api }, this, rect) {
        Ok(rows) => Ok(rows),
        Err(Stopped::Unread(unread)) => told(api, Err(unread)),
        Err(Stopped::Broken(what)) => Err(state(what).into()),
        Err(Stopped::Host(halt)) => Err(halt),
    }
}
