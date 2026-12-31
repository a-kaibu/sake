//! 画面の大きさに付いて動く GetSystemMetrics の値と、WM_GETMINMAXINFO の計算。

use sake_geom::{Point, Rect, Size};

use crate::insets::Insets;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 画面の幅と高さに付いて動く GetSystemMetrics の番号の、幅の側 (SM_CXSCREEN・SM_CXFULLSCREEN・SM_CXMAXTRACK・SM_CXMAXIMIZED・SM_CXVIRTUALSCREEN)。
const WIDE: [i32; 5] = [0, 16, 59, 61, 78];
/// 高さの側。
const TALL: [i32; 5] = [1, 17, 60, 62, 79];
/// 値を測った画面。
const MEASURED: Size<i32> = Size { width: 1024, height: 768 };

/// GetSystemMetrics の番号とその値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metric {
    /// 番号。
    pub index: i32,
    /// 値。
    pub value: i32,
}

/// 測った画面の値 `metric` の、画面 `screen` での値。画面の幅か高さに付いて動く番号は差だけ動き、他は変わらない。
///
/// # 契約
/// - 後: 幅の側の番号は幅の差、高さの側は高さの差だけ動かした値 @kani(user_screen_metrics_follow_the_screen)
#[must_use]
pub fn on_screen(screen: Size<i32>, Metric { index, value }: Metric) -> i32 {
    if WIDE.contains(&index) {
        value.saturating_add(screen.width.saturating_sub(MEASURED.width))
    } else if TALL.contains(&index) {
        value.saturating_add(screen.height.saturating_sub(MEASURED.height))
    } else {
        value
    }
}

/// 窓の大きさの下限と上限 (測った画面の値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// SM_CXMINTRACK・SM_CYMINTRACK。
    pub min: Size<i32>,
    /// SM_CXMAXTRACK・SM_CYMAXTRACK。
    pub max: Size<i32>,
}

/// WM_GETMINMAXINFO に入れて渡す初めの値の 10 の語。
///
/// # 契約
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize は下限、ptMaxTrackSize は画面に合わせた上限 @test(the_maximized_window_covers_the_screen_and_its_frame)
#[must_use]
pub fn min_max_words(screen: Size<i32>, insets: Insets, Limits { min, max }: Limits) -> [i32; 10] {
    let border = insets.border.saturating_add(insets.edge);
    [
        0,
        0,
        screen.width.saturating_add(border.saturating_mul(2)),
        screen.height.saturating_add(border.saturating_mul(2)),
        border.saturating_neg(),
        border.saturating_neg(),
        min.width,
        min.height,
        on_screen(screen, Metric { index: WIDE[2], value: max.width }),
        on_screen(screen, Metric { index: TALL[2], value: max.height }),
    ]
}

/// 子のウィンドウの WM_GETMINMAXINFO の初めの値: `words` の ptMaxSize を、親のクライアント `area` を枠の幅だけ四方に広げた大きさにする。
/// 追う大きさの範囲は画面のまま (guest/childcaption.golden)。
///
/// # 契約
/// - 後: 三つ目と四つ目の語だけを替える @test(a_child_maximizes_over_its_parent)
#[must_use]
pub const fn over_parent(words: [i32; 10], area: Size<i32>, insets: Insets) -> [i32; 10] {
    let [a, b, _, _, c, d, e, f, g, h] = words;
    let frame = insets.border.saturating_add(insets.edge).saturating_mul(2);
    [a, b, area.width.saturating_add(frame), area.height.saturating_add(frame), c, d, e, f, g, h]
}

/// 大きさを下限 `min` 以上にした長方形。
///
/// # 契約
/// - 後: 左上は同じで、幅と高さが下限より小さければ下限 @kani(user_tracked_floor)
#[must_use]
pub fn floored(rect: Rect<i32>, min: Size<i32>) -> Rect<i32> {
    Rect { right: rect.right.max(rect.left.saturating_add(min.width)), bottom: rect.bottom.max(rect.top.saturating_add(min.height)), ..rect }
}

/// 大きさ `size` の範囲の中央の点。
///
/// # 契約
/// - 後: 幅と高さの半分 (0 へ切り捨て) @test(the_centre_is_half_the_size) @test(sake::guests screenhd::the_default_host_matches_windows)
#[must_use]
pub const fn centred(size: Size<i32>) -> Point<i32> {
    Point { x: size.width / 2, y: size.height / 2 }
}
