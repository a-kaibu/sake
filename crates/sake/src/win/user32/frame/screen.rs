//! 画面の大きさに付いて動く GetSystemMetrics の値と、WM_GETMINMAXINFO の初めの値。

use super::once::SM_CXSCREEN;
use super::{Insets, Rect, MAX_TRACK, MIN_TRACK, SM_CXMAXTRACK_INDEX, SM_CYMAXTRACK_INDEX};
use crate::run::Screen;

/// 既定の画面で測った GetSystemMetrics の番号 `index` の値 `value` の、画面 `screen` での値。画面の幅か高さに付いて動く番号は差だけ動き、
/// 他は変わらない。
///
/// # 契約
/// - 後: SM_CXSCREEN・SM_CXFULLSCREEN・SM_CXMAXTRACK・SM_CXMAXIMIZED・SM_CXVIRTUALSCREEN は幅の差、SM_CYSCREEN・SM_CYFULLSCREEN・SM_CYMAXTRACK・SM_CYMAXIMIZED・SM_CYVIRTUALSCREEN は高さの差だけ動かした値 @test(sake::guests screenhd::the_default_host_matches_windows) @kani(user_screen_metrics_follow_the_screen)
///
/// 篩型で絞らない: 番号や語はどの値でも (足すだけ)
#[flux_rs::spec(fn(Screen, i32, i32) -> i32)]
pub(in crate::win::user32) const fn on_screen(screen: Screen, index: i32, value: i32) -> i32 {
    let ((width, height), (measured_width, measured_height)) = (screen.size(), Screen::Xga.size());
    match index {
        SM_CXSCREEN | 16 | SM_CXMAXTRACK_INDEX | 61 | 78 => value.saturating_add(width.saturating_sub(measured_width)),
        1 | 17 | SM_CYMAXTRACK_INDEX | 62 | 79 => value.saturating_add(height.saturating_sub(measured_height)),
        _ => value,
    }
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize・ptMaxTrackSize は SM_CXMINTRACK・SM_CXMAXTRACK の組 @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Screen, Insets) -> Vec<u8>)]
pub fn min_max(screen: Screen, insets: Insets) -> Vec<u8> {
    let border = insets.border.saturating_add(insets.edge);
    let (width, height) = screen.size();
    let words = [
        0,
        0,
        width.saturating_add(border.saturating_mul(2)),
        height.saturating_add(border.saturating_mul(2)),
        border.saturating_neg(),
        border.saturating_neg(),
        MIN_TRACK.0,
        MIN_TRACK.1,
        on_screen(screen, SM_CXMAXTRACK_INDEX, MAX_TRACK.0),
        on_screen(screen, SM_CYMAXTRACK_INDEX, MAX_TRACK.1),
    ];
    crate::guest::le_bytes(&words)
}

/// 手続きが戻した WM_GETMINMAXINFO の答え `info` で、動かす長方形 `rect` の大きさを収めたもの。
///
/// 手続きが SM_CXMINTRACK・SM_CYMINTRACK より小さい ptMinTrackSize を書いても、その大きさより小さくはならない (Windows 実機
/// guest/movequiet.golden の limits.flat・tiny・narrow)。
///
/// # 契約
/// - 拒む: 40 バイトでなければ `None`
/// - 後: [`super::track`] の長方形の、幅を SM_CXMINTRACK 以上、高さを SM_CYMINTRACK 以上にしたもの (左上は同じ) @test(sake::guests movequiet::the_default_host_matches_windows) @kani(user_tracked_floor)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(Rect, &[u8]) -> Option<Rect>)]
pub fn tracked(rect: Rect, info: &[u8]) -> Option<Rect> {
    super::track(rect, info).map(floored)
}

/// 大きさを SM_CXMINTRACK・SM_CYMINTRACK 以上にした長方形。
///
/// # 契約
/// - 後: 左上は同じで、幅と高さがその値より小さければその値 @kani(user_tracked_floor)
///
/// 篩型で絞らない: 長方形はどの値でも (比べて足すだけ)
#[flux_rs::spec(fn(Rect) -> Rect)]
pub(in crate::win::user32) fn floored(rect: Rect) -> Rect {
    Rect { right: rect.right.max(rect.left.saturating_add(MIN_TRACK.0)), bottom: rect.bottom.max(rect.top.saturating_add(MIN_TRACK.1)), ..rect }
}
