//! 長方形・点・大きさ・範囲。user32 のウィンドウの座標 (`Rect<i32>`)、DirectDraw の面の矩形 (`Rect<i32>`)、GDI の装置の座標
//! (`Rect<i64>`) が同じ型を使う。長方形はどれも左と上の辺を含み、右と下の辺を含まない。
//!
//! これらの型はここだけで定義する。二つの数を並べて渡すと、順を取り違えてもコンパイルが通る。呼ぶ側は
//! `Size { width, height }` のように、どの数が何かを名前で書く。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod bands;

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
    #[save(1)]
    pub left: T,
    /// 上。
    #[save(2)]
    pub top: T,
    /// 右。
    #[save(3)]
    pub right: T,
    /// 下。
    #[save(4)]
    pub bottom: T,
}

/// 点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Point<T> {
    /// 横。
    #[save(1)]
    pub x: T,
    /// 縦。
    #[save(2)]
    pub y: T,
}

/// 大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Size<T> {
    /// 幅。
    #[save(1)]
    pub width: T,
    /// 高さ。
    #[save(2)]
    pub height: T,
}

impl<T> From<[T; 2]> for Size<T> {
    /// 並び `[幅, 高さ]` の大きさ。
    fn from([width, height]: [T; 2]) -> Self {
        Size { width, height }
    }
}

impl<T> From<Size<T>> for [T; 2] {
    /// 並び `[幅, 高さ]`。
    fn from(Size { width, height }: Size<T>) -> Self {
        [width, height]
    }
}

/// 始まりと長さで表す範囲 (番地・バイトの位置・添字)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Span<T> {
    /// 始まり。
    #[save(1)]
    pub start: T,
    /// 長さ。
    #[save(2)]
    pub len: T,
}

impl Rect<u32> {
    /// 幅と高さが `pixels` の画素の全て。
    ///
    /// # 契約
    /// - 後: 左上から `pixels` の範囲 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[must_use]
    pub const fn whole(pixels: Size<u32>) -> Rect<u32> {
        Rect { left: 0, top: 0, right: pixels.width, bottom: pixels.height }
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 幅と高さ。逆さまの向きは 0 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (引くだけ)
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

impl<T> From<[T; 2]> for Point<T> {
    /// 頂点の並び `[横, 縦]` の点。
    fn from([x, y]: [T; 2]) -> Self {
        Point { x, y }
    }
}

/// 点を向きとして計算できる成分の型。あふれと特別な値の扱いは成分の型が決める。
pub trait Component: Copy {
    /// 和。
    #[must_use]
    fn plus(self, other: Self) -> Self;
    /// 差。
    #[must_use]
    fn minus(self, other: Self) -> Self;
    /// 積。
    #[must_use]
    fn product(self, other: Self) -> Self;
    /// 符号を反した数。
    #[must_use]
    fn negated(self) -> Self;
}

impl<T: Component> core::ops::Add for Point<T> {
    type Output = Point<T>;
    fn add(self, other: Point<T>) -> Point<T> {
        Point { x: self.x.plus(other.x), y: self.y.plus(other.y) }
    }
}

impl<T: Component> core::ops::Sub for Point<T> {
    type Output = Point<T>;
    fn sub(self, other: Point<T>) -> Point<T> {
        Point { x: self.x.minus(other.x), y: self.y.minus(other.y) }
    }
}

impl<T: Component> core::ops::Neg for Point<T> {
    type Output = Point<T>;
    fn neg(self) -> Point<T> {
        Point { x: self.x.negated(), y: self.y.negated() }
    }
}

impl<T: Component> Point<T> {
    /// 向きとしての `by` 倍。
    #[must_use]
    pub fn times(self, by: T) -> Point<T> {
        Point { x: self.x.product(by), y: self.y.product(by) }
    }

    /// 向きとしての内積。
    #[must_use]
    pub fn along(self, other: Point<T>) -> T {
        self.x.product(other.x).plus(self.y.product(other.y))
    }

    /// 向きとしての外積。自身から `other` への回り方が時計回り (縦は下向き) なら正。
    #[must_use]
    pub fn across(self, other: Point<T>) -> T {
        self.x.product(other.y).minus(self.y.product(other.x))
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
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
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
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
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
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub fn size(self) -> (u32, u32) {
        let span = |from: i32, to: i32| u32::clamped(i64::from(to).saturating_sub(i64::from(from)));
        (span(self.left, self.right), span(self.top, self.bottom))
    }

    /// 幅。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 拒む: 右が左より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 右と左の差 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub fn width(self) -> Option<u32> {
        u32::try_from(i64::from(self.right).checked_sub(i64::from(self.left))?).ok().filter(|width| *width > 0)
    }

    /// 高さ。空か裏返しなら `None`。
    ///
    /// # 契約
    /// - 拒む: 下が上より大きくなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 下と上の差 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub fn height(self) -> Option<u32> {
        u32::try_from(i64::from(self.bottom).checked_sub(i64::from(self.top))?).ok().filter(|height| *height > 0)
    }

    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 拒む: どれかが 32 ビットの符号つきに収まらなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 左上が `corner`、右下が大きさだけ足した点の矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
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
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ None)
    #[must_use]
    pub fn relative_to(self, origin: Point<i32>) -> Option<Rect<u32>> {
        let left = u32::try_from(self.left.checked_sub(origin.x)?).ok()?;
        let top = u32::try_from(self.top.checked_sub(origin.y)?).ok()?;
        let (width, height) = self.size();
        Some(Rect { left, top, right: left.checked_add(width)?, bottom: top.checked_add(height)? })
    }

    /// 平行に動かす (32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 四辺に `by` を足した矩形で、`by` の符号を反した分だけ動かせば元に戻る @kani(user_wrapped_rect)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標はどの値でも (32 ビットで回して足すだけ)
    pub const fn wrapped(self, by: Point<i32>) -> Rect<i32> {
        Rect { left: self.left.wrapping_add(by.x), top: self.top.wrapping_add(by.y), right: self.right.wrapping_add(by.x), bottom: self.bottom.wrapping_add(by.y) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 拒む: どれかの辺があふれれば `None` @test(rectangles_follow_their_corners)
    /// - 後: 四辺を `by` だけ動かした矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub fn moved(self, by: Point<i32>) -> Option<Self> {
        Some(Rect {
            left: self.left.checked_add(by.x)?,
            top: self.top.checked_add(by.y)?,
            right: self.right.checked_add(by.x)?,
            bottom: self.bottom.checked_add(by.y)?,
        })
    }

    /// # 契約
    /// - 後: クライアントの左上を足して画面の座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub const fn to_screen(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_add(self.left), y: pt.y.wrapping_add(self.top) }
    }

    /// # 契約
    /// - 後: クライアントの左上を引いてクライアントの座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub const fn to_client(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_sub(self.left), y: pt.y.wrapping_sub(self.top) }
    }
}

impl Rect<i64> {
    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 後: 左上が `corner`、右下が大きさを (上限で止めて) 足した点の矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (上限で止めて足すだけ)
    pub const fn at(corner: Point<i64>, size: Size<i64>) -> Rect<i64> {
        Rect { left: corner.x, top: corner.y, right: corner.x.saturating_add(size.width), bottom: corner.y.saturating_add(size.height) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 後: 各点を `by` だけ動かした矩形 (上限で止める) @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub const fn shift(self, by: Point<i64>) -> Rect<i64> {
        Rect {
            left: self.left.saturating_add(by.x),
            top: self.top.saturating_add(by.y),
            right: self.right.saturating_add(by.x),
            bottom: self.bottom.saturating_add(by.y),
        }
    }

    /// `cut` に重ならない部分 (互いに重ならない 4 つまでの矩形。上・下の帯と、その間の左・右)。
    ///
    /// # 契約
    /// - 後: `cut` に含まれない点をちょうど一度ずつ含む、空でない 4 つまでの矩形 @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    pub fn subtract(self, cut: Rect<i64>) -> Vec<Rect<i64>> {
        self.pieces(cut).into_iter().filter(|piece| !piece.is_empty()).collect()
    }

    /// `cut` を除いた残りの、上・下・左・右の矩形 (重ならなければ一つ目が `self` そのもの)。空の矩形も入る。
    ///
    /// # 契約
    /// - 後: `self` にあって `cut` に無い点はちょうど一つの矩形に、他の点はどの矩形にも入らない @kani(gdi_region_remove) @test(regions_hold_exactly_their_points)
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (比べて並べるだけ)
    #[must_use]
    pub fn pieces(self, cut: Rect<i64>) -> [Rect<i64>; 4] {
        let overlap = self.intersect(cut);
        if overlap.is_empty() {
            let none = Rect { left: 0, top: 0, right: 0, bottom: 0 };
            return [self, none, none, none];
        }
        [
            Rect { left: self.left, top: self.top, right: self.right, bottom: overlap.top },
            Rect { left: self.left, top: overlap.bottom, right: self.right, bottom: self.bottom },
            Rect { left: self.left, top: overlap.top, right: overlap.left, bottom: overlap.bottom },
            Rect { left: overlap.right, top: overlap.top, right: self.right, bottom: overlap.bottom },
        ]
    }
}

/// `a` から `b` への辺の、点 `at` での値 (右側が正)。面の上で時計回りの三角形なら、三つ目の頂点で正。
///
/// # 契約
/// - 後: 辺と点の外積 (上限で止める) @test(sake::guests d3d9draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (上限で止める)
#[must_use]
pub const fn edge(a: Point<i64>, b: Point<i64>, at: Point<i64>) -> i64 {
    let across = b.x.saturating_sub(a.x).saturating_mul(at.y.saturating_sub(a.y));
    across.saturating_sub(b.y.saturating_sub(a.y).saturating_mul(at.x.saturating_sub(a.x)))
}
