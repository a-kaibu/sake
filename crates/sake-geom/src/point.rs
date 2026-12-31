//! 点と大きさ。

use super::*;

/// 点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Point<T> {
    /// 横。
    pub x: T,
    /// 縦。
    pub y: T,
}

/// 大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Size<T> {
    /// 幅。
    pub width: T,
    /// 高さ。
    pub height: T,
}

impl Point<i32> {
    /// Windows が 1 語に詰める点 (下の語が横、上の語が縦の符号つき 16 ビット。MAKELPARAM の形)。
    ///
    /// # 契約
    /// - 後: 二つの語を符号つきに読んだ組 @test(tests::a_packed_word_holds_two_signed_halves)
    #[must_use]
    pub fn from_words(packed: u32) -> Self {
        let [x0, x1, y0, y1] = packed.to_le_bytes();
        Point { x: i32::from(i16::from_le_bytes([x0, x1])), y: i32::from(i16::from_le_bytes([y0, y1])) }
    }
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
