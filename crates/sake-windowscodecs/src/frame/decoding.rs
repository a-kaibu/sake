//! core の [`sake_windowscodecs_core::frame`] に、流れと最後のエラーと置き場の数を渡す殻。

use super::*;
use std::ops::Range;
use sake_windowscodecs_core::frame::{self as core, Frames, Stopped};
use sake_windowscodecs_core::source::Objects;

/// 呼んでいる方法の名前を持つ、絵を読む物。
struct Watch<'a, 'b, 'c> {
    /// 実行の文脈。
    ctx: &'a mut Ctx<'b, 'c, Windowscodecs>,
    /// 呼んでいる方法。
    api: &'static str,
}

impl Frames for Watch<'_, '_, '_> {
    type Error = Halt;

    fn objects(&mut self) -> &mut Objects {
        &mut self.ctx.dll_mut().objects
    }

    fn spot(&mut self, tap: Tap) -> Result<Spot<u64>, Halt> {
        flow::spot(self.ctx, self.api, tap)
    }

    fn place(&mut self, tap: Tap, at: u64) -> Result<(), Halt> {
        flow::placed_at(self.ctx, self.api, tap, at)
    }

    fn pull(&mut self, tap: Tap, count: u32) -> Result<Vec<u8>, Halt> {
        flow::pull(self.ctx, self.api, tap, count)
    }

    fn cast_off(&mut self, tap: Tap, reader: u32) -> Result<(), Halt> {
        flow::cast_off(self.ctx, self.api, tap, reader)
    }

    fn resets_error(&mut self, tap: Tap) -> Result<bool, Halt> {
        Ok(flow::resets_error(self.ctx, self.api, tap)?)
    }

    fn last_error(&mut self) -> Result<u32, Halt> {
        Ok(self.ctx.last_error()?)
    }

    fn take_room(&mut self) -> Result<(), Halt> {
        if self.ctx.dll_mut().rooms.take() {
            self.ctx.set_last_error(WinError::SUCCESS)?;
        }
        Ok(())
    }
}

/// core の止まり方を、呼んでいる方法の答えにする。
///
/// # 契約
/// - 後: 測っていない使い方はその名で止まり、失敗はその HRESULT @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicphantom::the_default_host_matches_windows)
fn halted(api: &'static str, stop: Stopped<Halt>) -> Halt {
    match stop {
        Stopped::Case(case) => unsupported(api, case).into(),
        Stopped::Refused(refusal) => refusal.into(),
        Stopped::Broken(what) => state(what).into(),
        Stopped::Host(halt) => halt,
    }
}

/// 絵の矩形の画素を読む。
///
/// # 契約
/// - 拒む: core の [`core::rows`] の拒むもの
/// - 後: core の [`core::rows`] の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicshrink::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
pub(crate) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Halt> {
    core::rows(&mut Watch { ctx, api }, this, rect, shrink).map_err(|stop| halted(api, stop))
}

/// 絵の矩形の画素。行は `seen` の番目。
///
/// # 契約
/// - 拒む: core の [`core::drawn`] の拒むもの
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows)
pub(crate) fn drawn(shot: &Picture, rect: Rect, seen: &[u32]) -> Result<Rows, Halt> {
    core::drawn(shot, rect, seen).map_err(|stop| halted("IWICBitmapSource::CopyPixels", stop))
}

/// ファイルの `range` を流れから読み直す。
///
/// # 契約
/// - 拒む: core の [`core::again`] の拒むもの
/// - 後: core の [`core::again`] @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
pub(crate) fn again(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, range: Range<u64>) -> Result<(), Halt> {
    core::again(&mut Watch { ctx, api }, this, range).map_err(|stop| halted(api, stop))
}

/// GIF の絵の見出しまで流れを読み進める。
///
/// # 契約
/// - 拒む: core の [`core::scanned`] の拒むもの
/// - 後: core の [`core::scanned`] @test(sake::guests wicreach::the_default_host_matches_windows) @test(sake::guests wicphantom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
pub(crate) fn scanned(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, upto: usize, counts: bool) -> Result<(), Halt> {
    core::scanned(&mut Watch { ctx, api }, this, upto, counts).map_err(|stop| halted(api, stop))
}

/// `this` の絵のデコーダーの状態を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: デコーダーの物でなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicframe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Decoding, End>)]
pub(crate) fn settle<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Decoding, End> {
    if let Object::Decoder(decoding) = object_mut(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// `this` のデコーダーの状態。`this` はデコーダーか、その絵のポインタ。
///
/// # 契約
/// - 拒む: デコーダーの物でなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicreach::the_default_host_matches_windows)
pub(crate) fn held<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Decoding, End> {
    if let Object::Decoder(decoding) = object(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}
