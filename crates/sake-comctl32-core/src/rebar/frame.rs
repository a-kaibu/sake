//! 帯の枠と、ウィンドウの大きさ。

use sake_geom::Rect;

use super::WS_BORDER;
use super::paint::{Fill, Shade};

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

/// WM_NCPAINT: 様式 `style` のウィンドウ `window` の枠を塗るもの (座標はウィンドウの左上から)。外の 1 画素は左と上が影の色で
/// 右と下が明るい色、内の 1 画素はその逆 (DrawEdge の EDGE_ETCHED)。WS_BORDER が無ければ `None`。
///
/// # 契約
/// - 後: 外、内の順で、各々は左と上の後に右と下 @test(the_border_stays_inside_the_window) @test(sake::guests rebarshow::the_default_host_matches_windows)
#[must_use]
pub fn etched(window: Rect<i32>, style: u32) -> Option<Vec<Fill>> {
    if edge(style) == 0 {
        return None;
    }
    let (width, height) = (window.right.saturating_sub(window.left), window.bottom.saturating_sub(window.top));
    let fill = |(left, top, right, bottom): (i32, i32, i32, i32), shade| Fill { rect: Rect { left, top, right, bottom }, shade };
    let ring = |inset: i32, near: Shade, far: Shade| {
        let (right, bottom) = (width.saturating_sub(inset), height.saturating_sub(inset));
        [
            fill((inset, inset, right.saturating_sub(1), inset.saturating_add(1)), near),
            fill((inset, inset, inset.saturating_add(1), bottom.saturating_sub(1)), near),
            fill((inset, bottom.saturating_sub(1), right, bottom), far),
            fill((right.saturating_sub(1), inset, right, bottom), far),
        ]
    };
    Some([ring(0, Shade::Shadow, Shade::Highlight), ring(1, Shade::Highlight, Shade::Shadow)].concat())
}
