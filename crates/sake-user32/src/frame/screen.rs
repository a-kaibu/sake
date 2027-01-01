//! 画面の大きさに付いて動く GetSystemMetrics の値と、WM_GETMINMAXINFO の初めの値。

use super::{FrameEra, Insets, Rect, MAX_TRACK, MIN_TRACK};
use sake_geom::Size;
use sake_user32_core::screen as core;
use sake_user32_core::sysmetrics;
use sake::run::Screen;

/// 画面 `screen` と決まり方 `era` での GetSystemMetrics の番号 `index` の値 ([`sysmetrics::measured_metric`])。
///
/// # 契約
/// - 後: GetSystemMetrics の答える値 @test(sake::guests dpimetrics::the_default_host_matches_windows)
pub(crate) fn measured_metric(screen: Screen, era: FrameEra, index: u32) -> Option<u32> {
    sysmetrics::measured_metric(size(screen), era, index)
}

/// 画面の大きさ。
pub(super) const fn size(screen: Screen) -> Size<i32> {
    let (width, height) = screen.size();
    Size { width, height }
}

/// SM_CXMINTRACK・SM_CYMINTRACK。
const fn least() -> Size<i32> {
    Size { width: MIN_TRACK.0, height: MIN_TRACK.1 }
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 後: [`core::min_max_words`] の語の並び @test(sake::translated guest::frame::the_translated_run_matches_windows)
#[must_use]
pub fn min_max(screen: Screen, insets: Insets) -> Vec<u8> {
    sake::guest::le_bytes(&words(screen, insets))
}

/// 子の WM_GETMINMAXINFO の初めの値: [`min_max`] の最大化の大きさを、親のクライアント `area` のものにする。
///
/// # 契約
/// - 後: [`core::over_parent`] の語の並び @test(sake::guests childcaption::the_default_host_matches_windows)
#[must_use]
pub(crate) fn min_max_within(screen: Screen, area: Size<i32>, insets: Insets) -> Vec<u8> {
    sake::guest::le_bytes(&core::over_parent(words(screen, insets), area, insets))
}

/// 画面 `screen` のウィンドウの MINMAXINFO の語。
fn words(screen: Screen, insets: Insets) -> [i32; 10] {
    let limits = core::Limits { min: least(), max: Size { width: MAX_TRACK.0, height: MAX_TRACK.1 } };
    core::min_max_words(size(screen), insets, limits)
}

/// 手続きが戻した WM_GETMINMAXINFO の答え `info` で、動かす長方形 `rect` の大きさを収めたもの。
///
/// 手続きが SM_CXMINTRACK・SM_CYMINTRACK より小さい ptMinTrackSize を書いても、その大きさより小さくはならない (Windows 実機
/// guest/movequiet.golden の limits.flat・tiny・narrow)。
///
/// # 契約
/// - 拒む: 40 バイトでなければ `None`
/// - 後: [`super::track`] の長方形の、幅を SM_CXMINTRACK 以上、高さを SM_CYMINTRACK 以上にしたもの (左上は同じ) @test(sake::guests movequiet::the_default_host_matches_windows) @kani(user_tracked_floor)
/// - 失敗: 何も変えない @test(sake::translated guest::frame::the_translated_run_matches_windows)
#[must_use]
pub fn tracked(rect: Rect, info: &[u8]) -> Option<Rect> {
    super::track(rect, info).map(floored)
}

/// 大きさを SM_CXMINTRACK・SM_CYMINTRACK 以上にした長方形。
pub(crate) fn floored(rect: Rect) -> Rect {
    core::floored(rect, least())
}
