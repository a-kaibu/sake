//! 長方形と点。user32 のウィンドウの座標 (`Rect<i32>`)、DirectDraw の面の矩形 (`Rect<i32>`)、GDI の装置の座標
//! (`Rect<i64>`) が同じ型を使う。長方形はどれも左と上の辺を含み、右と下の辺を含まない。
//!
//! 長方形と点の型はここだけで定義する (sake-lint の規則 geom-types)。

/// 長方形 (left, top, right, bottom)。左と上の辺を含み、右と下の辺を含まない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// 点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point<T> {
    /// 横。
    pub x: T,
    /// 縦。
    pub y: T,
}

impl Rect<u32> {
    /// 幅と高さが `pixels` の画素の全て。
    ///
    /// # 契約
    /// - 後: 左上から `pixels` の範囲 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; 2]) -> Rect<u32>)]
    #[must_use]
    pub const fn whole([right, bottom]: [u32; 2]) -> Rect<u32> {
        Rect { left: 0, top: 0, right, bottom }
    }

    /// 幅と高さ。
    ///
    /// # 契約
    /// - 後: 幅と高さ。逆さまの向きは 0 @kani(d2d_areas_meet)
    ///
    /// 篩型で絞らない: 範囲はどの値でも (引くだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 2])]
    #[must_use]
    pub const fn sides(self) -> [u32; 2] {
        [self.right.saturating_sub(self.left), self.bottom.saturating_sub(self.top)]
    }

    /// 全ての画素の位置 (上の行から、左から)。
    pub fn places(&self) -> impl Iterator<Item = (u32, u32)> {
        let Rect { left, top, right, bottom } = *self;
        (top..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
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
    pub fn contains(self, x: T, y: T) -> bool {
        self.left <= x && x < self.right && self.top <= y && y < self.bottom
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
    #[flux_rs::spec(fn(Self) -> [u8; 16])]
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
    #[flux_rs::spec(fn([u8; 16]) -> Rect<i32>)]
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
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    pub fn size(self) -> (u32, u32) {
        let span = |from: i32, to: i32| u32::try_from(i64::from(to).saturating_sub(i64::from(from))).unwrap_or(0);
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
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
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
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub fn height(self) -> Option<u32> {
        u32::try_from(i64::from(self.bottom).checked_sub(i64::from(self.top))?).ok().filter(|height| *height > 0)
    }

    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 拒む: どれかが 32 ビットの符号つきに収まらなければ `None` @test(rectangles_follow_their_corners)
    /// - 後: 左上が (left, top)、右下が大きさだけ足した点の矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<Rect<i32>>)]
    pub fn at(left: u32, top: u32, width: u32, height: u32) -> Option<Self> {
        let left = i32::try_from(left).ok()?;
        let top = i32::try_from(top).ok()?;
        Some(Rect { left, top, right: left.checked_add(i32::try_from(width).ok()?)?, bottom: top.checked_add(i32::try_from(height).ok()?)? })
    }

    /// 平行に動かす (32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 四辺に (dx, dy) を足した矩形で、(-dx, -dy) だけ動かせば元に戻る @kani(user_wrapped_rect)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標はどの値でも (32 ビットで回して足すだけ)
    #[flux_rs::spec(fn(Self, i32, i32) -> Rect<i32>)]
    pub const fn wrapped(self, dx: i32, dy: i32) -> Rect<i32> {
        Rect { left: self.left.wrapping_add(dx), top: self.top.wrapping_add(dy), right: self.right.wrapping_add(dx), bottom: self.bottom.wrapping_add(dy) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 拒む: どれかの辺があふれれば `None` @test(rectangles_follow_their_corners)
    /// - 後: 四辺を (dx, dy) だけ動かした矩形 @test(rectangles_follow_their_corners)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(Self, i32, i32) -> Option<Rect<i32>>)]
    pub fn moved(self, dx: i32, dy: i32) -> Option<Self> {
        Some(Rect {
            left: self.left.checked_add(dx)?,
            top: self.top.checked_add(dy)?,
            right: self.right.checked_add(dx)?,
            bottom: self.bottom.checked_add(dy)?,
        })
    }

    /// # 契約
    /// - 後: クライアントの左上を足して画面の座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(Self, Point<i32>) -> Point<i32>)]
    pub const fn to_screen(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_add(self.left), y: pt.y.wrapping_add(self.top) }
    }

    /// # 契約
    /// - 後: クライアントの左上を引いてクライアントの座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(Self, Point<i32>) -> Point<i32>)]
    pub const fn to_client(self, pt: Point<i32>) -> Point<i32> {
        Point { x: pt.x.wrapping_sub(self.left), y: pt.y.wrapping_sub(self.top) }
    }
}

impl Rect<i64> {
    /// 左上と大きさから。
    ///
    /// # 契約
    /// - 後: 左上が (x, y)、右下が大きさを (上限で止めて) 足した点の矩形 @test(layouts_refuse_what_they_cannot_hold)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (上限で止めて足すだけ)
    #[flux_rs::spec(fn(i64, i64, i64, i64) -> Rect<i64>)]
    pub const fn at(x: i64, y: i64, width: i64, height: i64) -> Rect<i64> {
        Rect { left: x, top: y, right: x.saturating_add(width), bottom: y.saturating_add(height) }
    }

    /// 平行に動かす。
    ///
    /// # 契約
    /// - 後: 各点を (dx, dy) だけ動かした矩形 (上限で止める) @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(Self, i64, i64) -> Rect<i64>)]
    pub const fn shift(self, dx: i64, dy: i64) -> Rect<i64> {
        Rect {
            left: self.left.saturating_add(dx),
            top: self.top.saturating_add(dy),
            right: self.right.saturating_add(dx),
            bottom: self.bottom.saturating_add(dy),
        }
    }

    /// `cut` に重ならない部分 (互いに重ならない 4 つまでの矩形。上・下の帯と、その間の左・右)。
    ///
    /// # 契約
    /// - 後: `cut` に含まれない点をちょうど一度ずつ含む、空でない 4 つまでの矩形 @test(regions_hold_exactly_their_points)
    #[must_use]
    ///
    /// 篩型で絞らない: 座標や寸法はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(Self, Rect<i64>) -> Vec<Rect<i64>>)]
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
    #[flux_rs::spec(fn(Self, Rect<i64>) -> [Rect<i64>; 4])]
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
#[flux_rs::spec(fn([i64; _], [i64; _], [i64; _]) -> i64)]
#[must_use]
pub const fn edge([ax, ay]: [i64; 2], [bx, by]: [i64; 2], [x, y]: [i64; 2]) -> i64 {
    let across = bx.saturating_sub(ax).saturating_mul(y.saturating_sub(ay));
    across.saturating_sub(by.saturating_sub(ay).saturating_mul(x.saturating_sub(ax)))
}
