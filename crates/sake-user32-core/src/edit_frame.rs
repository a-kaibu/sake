//! 一行の入力欄の、枠の有無による文字の位置。
//!
//! Windows 実機 (guest/editline.golden) で測った決まり: 縁 (WS_EX_CLIENTEDGE) のある欄は、文字とキャレットと押した所の位置が、
//! 縁の無い欄より右と下へ 1 画素ずれる。

use sake_geom::Point;

#[cfg(test)]
mod tests;

/// 入力欄の左右の余白 (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    /// 左の余白。
    pub left: i32,
    /// 右の余白。
    pub right: i32,
}

/// 一行の入力欄の枠。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// WS_EX_CLIENTEDGE があるか。
    pub edged: bool,
}

impl Frame {
    /// 文字の欄の、クライアントの端からのずれ (画素)。
    ///
    /// # 契約
    /// - 後: 縁があれば 1、無ければ 0 @test(the_text_moves_one_pixel_inside_an_edge) @test(sake::guests editline::the_default_host_matches_windows)
    #[must_use]
    pub const fn inset(self) -> i64 {
        if self.edged { 1 } else { 0 }
    }

    /// 左の余白が `margin` の欄の、一文字目の左上。
    ///
    /// # 契約
    /// - 後: 余白にずれを足した x と、ずれの y @test(the_text_moves_one_pixel_inside_an_edge) @test(sake::guests editline::the_default_host_matches_windows)
    #[must_use]
    pub fn origin(self, margin: i32) -> Point<i64> {
        Point { x: i64::from(margin).saturating_add(self.inset()), y: self.inset() }
    }

    /// 幅 `width` の欄の、左右の余白 `margins` の内の、文字の入る幅。
    ///
    /// # 契約
    /// - 後: 幅から二つの余白と両側のずれを引いたもの @test(the_text_moves_one_pixel_inside_an_edge)
    #[must_use]
    pub fn room(self, width: u32, Margins { left, right }: Margins) -> i64 {
        i64::from(width).saturating_sub(self.origin(left).x).saturating_sub(i64::from(right)).saturating_sub(self.inset())
    }
}
