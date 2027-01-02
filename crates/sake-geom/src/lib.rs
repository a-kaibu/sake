//! 長方形・点・大きさ・範囲。user32 のウィンドウの座標 (`Rect<i32>`)、DirectDraw の面の矩形 (`Rect<i32>`)、GDI の装置の座標
//! (`Rect<i64>`) が同じ型を使う。長方形はどれも左と上の辺を含み、右と下の辺を含まない。
//!
//! これらの型はここだけで定義する。二つの数を並べて渡すと、順を取り違えてもコンパイルが通る。呼ぶ側は
//! `Size { width, height }` のように、どの数が何かを名前で書く。

mod fill;
pub use fill::{Depth, FillRule};
mod point;
pub use point::{Point, Size, Component};
mod wide;
pub use wide::edge;

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod bands;
pub mod division;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_num::Clamped;

/// 長方形 (left, top, right, bottom)。左と上の辺を含み、右と下の辺を含まない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Rect<T> {
    /// 左。
    pub left: T,
    /// 上。
    pub top: T,
    /// 右。
    pub right: T,
    /// 下。
    pub bottom: T,
}

/// 始まりと長さで表す範囲 (番地・バイトの位置・添字)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Span<T> {
    /// 始まり。
    pub start: T,
    /// 長さ。
    pub len: T,
}

impl Rect<u32> {
    /// 幅と高さが `pixels` の画素の全て。
    ///
    /// # 契約
    /// - 後: 左上から `pixels` の範囲 @kani(d2d_areas_meet)
    #[must_use]
    pub const fn whole(pixels: Size<u32>) -> Rect<u32> {
        Rect { left: 0, top: 0, right: pixels.width, bottom: pixels.height }
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 幅と高さ。逆さまの向きは 0 @kani(d2d_areas_meet)
    #[must_use]
    pub const fn sides(self) -> Size<u32> {
        Size { width: self.right.saturating_sub(self.left), height: self.bottom.saturating_sub(self.top) }
    }

    /// 全ての画素の位置 (上の行から、左から)。
    pub fn places(&self) -> impl Iterator<Item = (u32, u32)> {
        let Rect { left, top, right, bottom } = *self;
        (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
    }
}

impl<T: Copy + Ord> Rect<T> {
    /// 重なり。重ならなければ空の矩形。
    ///
    /// # 契約
    /// - 後: 両方に含まれる点だけを含む矩形 (重ならなければ空) @test(intersection_is_the_common_points)
    #[must_use]
    pub fn intersect(self, other: Rect<T>) -> Rect<T> {
        Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// 重なり。重ならなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 共通の点が無ければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 両方に入る点だけを持つ空でない矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn overlap(self, other: Self) -> Option<Self> {
        Some(self.intersect(other)).filter(|rect| !rect.is_empty())
    }

    /// 空か。
    ///
    /// # 契約
    /// - 後: 含む点が無ければ真 @test(intersection_is_the_common_points)
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// 点を含むか。
    ///
    /// # 契約
    /// - 後: 左と上を含み、右と下を含まない範囲に点があれば真 @test(intersection_is_the_common_points)
    #[must_use]
    pub fn contains(self, at: Point<T>) -> bool {
        self.left <= at.x && at.x < self.right && self.top <= at.y && at.y < self.bottom
    }
}

impl Rect<i32> {
    /// RECT の 16 バイト。
    ///
    /// # 契約
    /// - 後: left・top・right・bottom を小さい端で並べた 16 バイト @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn bytes(self) -> [u8; 16] {
        let mut out = [0u8; 16];
        for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip([self.left, self.top, self.right, self.bottom]) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// RECT の 16 バイトから。
    ///
    /// # 契約
    /// - 後: [`Rect::bytes`] の逆。4 バイトずつ小さい端から読んだ左・上・右・下 @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn from_bytes(bytes: [u8; 16]) -> Rect<i32> {
        let word = |at: usize| -> i32 {
            let mut four = [0u8; 4];
            if let Some(part) = bytes.get(at..at.saturating_add(4)) {
                four.copy_from_slice(part);
            }
            i32::from_le_bytes(four)
        };
        Rect { left: word(0), top: word(4), right: word(8), bottom: word(12) }
    }

    /// 幅と高さ (負なら 0)。
    ///
    /// # 契約
    /// - 後: 幅と高さ (負なら 0、u32 に収まらなければ 0) @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn size(self) -> Size<u32> {
        let span = |from: i32, to: i32| u32::clamped(i64::from(to).saturating_sub(i64::from(from)));
        Size { width: span(self.left, self.right), height: span(self.top, self.bottom) }
    }

    /// 幅。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 拒む: 右が左より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 右と左の差 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn width(self) -> Option<u32> {
        u32::try_from(i64::from(self.right).checked_sub(i64::from(self.left))?).ok().filter(|width| *width > 0)
    }

    /// 高さ。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 拒む: 下が上より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 下と上の差 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn height(self) -> Option<u32> {
        u32::try_from(i64::from(self.bottom).checked_sub(i64::from(self.top))?).ok().filter(|height| *height > 0)
    }

    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 拒む: どれかが 32 ビットの符号つきに収まらなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 左上が `corner`、右下が大きさだけ足した点の矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn at(corner: Point<u32>, size: Size<u32>) -> Option<Self> {
        let left = i32::try_from(corner.x).ok()?;
        let top = i32::try_from(corner.y).ok()?;
        Some(Rect { left, top, right: left.checked_add(i32::try_from(size.width).ok()?)?, bottom: top.checked_add(i32::try_from(size.height).ok()?)? })
    }

    /// 角 `origin` を原点とした座標の長方形。
    ///
    /// # 契約
    /// - 拒む: 左か上が `origin` より前か、32 ビットに収まらなければ `None`
    /// - 後: 大きさは同じで、左上は `origin` からの差 @test(tests::a_relative_rect_keeps_its_size)
    #[must_use]
    pub fn relative_to(self, origin: Point<i32>) -> Option<Rect<u32>> {
        let left = u32::try_from(self.left.checked_sub(origin.x)?).ok()?;
        let top = u32::try_from(self.top.checked_sub(origin.y)?).ok()?;
        let Size { width, height } = self.size();
        Some(Rect { left, top, right: left.checked_add(width)?, bottom: top.checked_add(height)? })
    }

    /// 平行に動かす (32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 四辺に `by` を足した矩形で、`by` の符号を反した分だけ動かせば元に戻る @kani(user_wrapped_rect)
    #[must_use]
    pub const fn wrapped(self, by: Point<i32>) -> Rect<i32> {
        Rect { left: self.left.wrapping_add(by.x), top: self.top.wrapping_add(by.y), right: self.right.wrapping_add(by.x), bottom: self.bottom.wrapping_add(by.y) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 拒む: どれかの辺があふれれば `None` @test(rectangles_follow_their_corners)
    /// - 後: 四辺を `by` だけ動かした矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    pub fn moved(self, by: Point<i32>) -> Option<Self> {
        Some(Rect {
            left: self.left.checked_add(by.x)?,
            top: self.top.checked_add(by.y)?,
            right: self.right.checked_add(by.x)?,
            bottom: self.bottom.checked_add(by.y)?,
        })
    }

    /// `origin` を原点にした座標へ動かす。[`Rect::relative_to`] と違い、前や上にはみ出た矩形は負の辺になる。
    ///
    /// # 契約
    /// - 拒む: どれかの辺があふれれば `None` @test(tests::moving_back_undoes_moving)
    /// - 後: 四辺から `origin` を引いた矩形 @test(tests::moving_back_undoes_moving)
    #[must_use]
    pub fn moved_back(self, origin: Point<i32>) -> Option<Self> {
        Some(Rect {
            left: self.left.checked_sub(origin.x)?,
            top: self.top.checked_sub(origin.y)?,
            right: self.right.checked_sub(origin.x)?,
            bottom: self.bottom.checked_sub(origin.y)?,
        })
    }

    /// # 契約
    /// - 後: クライアントの左上を足して画面の座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    pub const fn to_screen(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_add(self.left), y: pt.y.wrapping_add(self.top) }
    }

    /// # 契約
    /// - 後: クライアントの左上を引いてクライアントの座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    pub const fn to_client(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_sub(self.left), y: pt.y.wrapping_sub(self.top) }
    }
}

