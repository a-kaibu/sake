//! 帯の枠と、ウィンドウの大きさ。

use sake_geom::Rect;

use super::WS_BORDER;

/// 版 5.82 の枠 (WS_BORDER) の幅。
const EDGE: i32 = 2;

/// 様式 `style` の帯の枠の幅。
const fn edge(style: u32) -> i32 {
    if style & WS_BORDER != 0 { EDGE } else { 0 }
}

/// WM_NCCALCSIZE: ウィンドウの長方形 `window` の、様式 `style` の帯のクライアント。小さいウィンドウでは辺が裏返る。
///
/// # 契約
/// - 後: WS_BORDER があれば四辺を 2 縮める @test(sake::guests rebar::the_default_host_matches_windows) @test(the_edge_is_two_pixels)
#[must_use]
pub const fn framed(window: Rect<i32>, style: u32) -> Rect<i32> {
    let edge = edge(style);
    Rect { left: window.left.saturating_add(edge), top: window.top.saturating_add(edge), right: window.right.saturating_sub(edge), bottom: window.bottom.saturating_sub(edge) }
}

/// 高さ `height` の帯を入れるウィンドウの高さ。
///
/// # 契約
/// - 後: 枠の分を足した高さ @test(the_edge_is_two_pixels) @test(sake::guests rebar::the_default_host_matches_windows)
#[must_use]
pub const fn outer_height(height: i32, style: u32) -> i32 {
    height.saturating_add(edge(style).saturating_mul(2))
}

/// クライアントの幅 (小さいウィンドウでは負)。
///
/// # 契約
/// - 後: [`framed`] の長方形の右と左の差 @test(the_edge_is_two_pixels)
#[must_use]
pub const fn client_width(window: Rect<i32>, style: u32) -> i32 {
    let client = framed(window, style);
    client.right.saturating_sub(client.left)
}

/// 帯の高さを `height` にするときの SetWindowPos の幅と高さ (幅は変えない)。
///
/// # 契約
/// - 後: 今のウィンドウの幅と [`outer_height`] @test(the_edge_is_two_pixels)
#[must_use]
pub const fn outer_size(window: Rect<i32>, height: i32, style: u32) -> [u32; 2] {
    [window.right.saturating_sub(window.left).cast_unsigned(), outer_height(height, style).cast_unsigned()]
}
