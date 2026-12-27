//! 画面の外のウィンドウを置くときの大きさと位置の計算。

use sake_geom::{Point, Rect, Size};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 今のウィンドウとクライアントの大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// ウィンドウ。
    pub now: Size<u32>,
    /// クライアント。
    pub client: Size<u32>,
}

/// 渡した大きさと今の大きさの関係。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    /// 今と同じ (大きさを変えない形も)。
    Same,
    /// 違う大きさで、枠を除いたクライアントが空でない。
    Resized,
    /// 違う大きさで、枠を除くとクライアントが残らない。
    Emptied,
}

/// 今の大きさ `now`、今のクライアントの大きさ `client` のウィンドウを大きさ `wanted` にするのがどれか。
///
/// # 契約
/// - 後: `wanted` が `now` と同じなら `Same`、幅も高さも枠 (`now` と `client` の差) より大きければ `Resized`、他は `Emptied` @kani(user_offscreen_sizing) @test(sake::guests bgigrow::the_default_host_matches_windows)
#[must_use]
pub const fn sizing(Sizes { now, client }: Sizes, wanted: Size<i32>) -> Sizing {
    let (frame_width, frame_height) = (now.width.saturating_sub(client.width), now.height.saturating_sub(client.height));
    if wanted.width >= 0 && wanted.height >= 0 && wanted.width.cast_unsigned() == now.width && wanted.height.cast_unsigned() == now.height {
        Sizing::Same
    } else if wanted.width > 0 && wanted.height > 0 && wanted.width.cast_unsigned() > frame_width && wanted.height.cast_unsigned() > frame_height {
        Sizing::Resized
    } else {
        Sizing::Emptied
    }
}

/// `from` の左上を `to` へ運ぶずれ (32 ビットで回る)。
///
/// # 契約
/// - 後: [`crate::rects::offset`] に渡すと左上が `to` になる @test(the_delta_moves_the_corner_there)
#[must_use]
pub const fn delta(from: Rect<i32>, to: Point<i32>) -> Point<i32> {
    Point { x: to.x.wrapping_sub(from.left), y: to.y.wrapping_sub(from.top) }
}

/// 左上を保ち、大きさを `size` にした長方形 (32 ビットで回る)。
///
/// # 契約
/// - 後: 右下は左上に大きさを足した所 @test(a_resized_rect_keeps_its_corner)
#[must_use]
pub const fn resized(rect: Rect<i32>, size: Size<i32>) -> Rect<i32> {
    Rect { right: rect.left.wrapping_add(size.width), bottom: rect.top.wrapping_add(size.height), ..rect }
}
