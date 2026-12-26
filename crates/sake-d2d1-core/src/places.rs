//! Direct2D の呼び出しが読み書きする番地・長さ・長方形の計算。

use sake_vector::real::Real;

/// 1/96 インチ。
const PER_INCH: i32 = 96;

/// ゲストのメモリに同じ間隔で並ぶもの。番地は 32 ビットで折り返す。
#[derive(Clone, Copy, Debug)]
pub struct Table {
    /// 初めの番地。
    pub base: u32,
    /// 一つの間隔のバイト数。
    pub stride: u32,
}

impl Table {
    /// `index` 番目の番地。
    ///
    /// # 契約
    /// - 後: 初めから間隔の `index` 倍。32 ビットで折り返す @test(tests::a_table_steps_by_its_stride)
    ///
    /// 篩型で絞らない: 番地と番号はどの値でも (折り返す)
    #[must_use]
    pub const fn at(self, index: u32) -> u32 {
        self.base.wrapping_add(index.wrapping_mul(self.stride))
    }
}

/// `count` 語のバイト数。
///
/// # 契約
/// - 後: 4 倍。32 ビットで折り返す @test(tests::words_and_pairs_are_counted)
///
/// 篩型で絞らない: 数はどの値でも (折り返す)
#[must_use]
pub const fn word_bytes(count: u32) -> u32 {
    count.wrapping_mul(4)
}

/// `count` 組を並べた語の数。
///
/// # 契約
/// - 後: 2 倍。32 ビットで折り返す @test(tests::words_and_pairs_are_counted)
///
/// 篩型で絞らない: 数はどの値でも (折り返す)
#[must_use]
pub const fn pair_words(count: u32) -> u32 {
    count.wrapping_mul(2)
}

/// 画素が横に `across` 個並ぶ行。
#[derive(Clone, Copy, Debug)]
pub struct Line {
    /// 画素の数。
    pub across: usize,
    /// 一画素のバイト数。
    pub each: usize,
}

impl Line {
    /// 行のバイト数。
    ///
    /// # 契約
    /// - 後: 数と大きさの積。収まらなければ最大の値 @test(tests::a_line_is_as_long_as_its_pixels)
    ///
    /// 篩型で絞らない: 数と大きさはどの値でも (止める)
    #[must_use]
    pub const fn bytes(self) -> usize {
        self.across.saturating_mul(self.each)
    }
}

/// 面の行の間隔のバイト数。
#[derive(Clone, Copy, Debug)]
pub struct Pitch(pub u32);

impl Pitch {
    /// `row` 行目の、面の初めからの位置。
    ///
    /// # 契約
    /// - 後: 間隔の `row` 倍。収まらなければ最大の値 @test(tests::rows_are_a_pitch_apart)
    ///
    /// 篩型で絞らない: 行はどの値でも (止める)
    #[must_use]
    pub const fn offset(self, row: u32) -> u32 {
        self.0.saturating_mul(row)
    }
}

/// 画素の行の並びの、初めの行。
#[derive(Clone, Copy, Debug)]
pub struct First(pub u32);

impl First {
    /// 初めから `count` 行目の行。
    ///
    /// # 契約
    /// - 後: 和。収まらなければ最大の値 @test(tests::rows_are_a_pitch_apart)
    ///
    /// 篩型で絞らない: 行はどの値でも (止める)
    #[must_use]
    pub const fn row(self, count: u32) -> u32 {
        self.0.saturating_add(count)
    }
}

/// 64 ビットの数を分けた二つの語。
#[derive(Clone, Copy, Debug)]
pub struct Halves {
    /// 下の語。
    pub low: u32,
    /// 上の語。
    pub high: u32,
}

impl Halves {
    /// 二つの語の 64 ビットの数。
    ///
    /// # 契約
    /// - 後: 下の 32 ビットが `low`、上が `high` @test(tests::two_words_make_one_number)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    pub fn joined(self) -> u64 {
        u64::from(self.high) << 32 | u64::from(self.low)
    }
}

/// `bytes` の `at` 番目の語。
///
/// # 契約
/// - 拒む: 語が中に収まらなければ None
/// - 後: 小さい端が先の 4 バイト @test(tests::a_word_is_read_where_it_lies)
///
/// 篩型で絞らない: 番号はどの値でも (無ければ None)
#[must_use]
pub fn word_at(bytes: &[u8], at: usize) -> Option<u32> {
    let found = bytes.get(at.checked_mul(4)?..)?.first_chunk()?;
    Some(u32::from_le_bytes(*found))
}

/// DrawGlyphRun の双方向の段 `level` が右から左か。
///
/// # 契約
/// - 後: 奇数の段なら真 @test(tests::odd_levels_run_right_to_left)
///
/// 篩型で絞らない: 段はどの値でも
#[must_use]
pub const fn right_to_left(level: u32) -> bool {
    level % 2 == 1
}

/// 一インチの点の数 `dots` の、1 DIP の画素の数。
///
/// # 契約
/// - 後: 横と縦の点の数 ÷ 96 @test(tests::dips_scale_by_the_dots_of_an_inch)
///
/// 篩型で絞らない: どの値でも (割るだけ)
#[must_use]
pub fn per_dip(dots: [Real; 2]) -> [Real; 2] {
    dots.map(|dots| dots / Real::from_int(PER_INCH))
}

/// 画素の数で測った大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Pixels(pub [Real; 2]);

impl Pixels {
    /// 1 DIP の画素の数が `scale` の面での、DIP の大きさ。
    ///
    /// # 契約
    /// - 後: 横と縦を別々に割る @test(tests::dips_scale_by_the_dots_of_an_inch)
    ///
    /// 篩型で絞らない: どの値でも (割るだけ)
    #[must_use]
    pub fn dips(self, scale: [Real; 2]) -> [Real; 2] {
        let ([width, height], [across, down]) = (self.0, scale);
        [width / across, height / down]
    }
}

/// 左上の角と大きさで表した長方形。
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// 左上の角。
    pub origin: [Real; 2],
    /// 幅と高さ。
    pub size: [Real; 2],
}

impl Placed {
    /// `[left, top, right, bottom]`。
    ///
    /// # 契約
    /// - 後: 右と下は角に大きさを足した値 @test(tests::a_placed_rectangle_has_these_edges)
    ///
    /// 篩型で絞らない: どの値でも (足すだけ)
    #[must_use]
    pub fn edges(self) -> [Real; 4] {
        let ([left, top], [width, height]) = (self.origin, self.size);
        [left, top, left + width, top + height]
    }

    /// 下へ `offset` ずらした長方形。
    ///
    /// # 契約
    /// - 後: 上の辺に `offset` を足す @test(tests::a_placed_rectangle_has_these_edges)
    ///
    /// 篩型で絞らない: どの値でも (足すだけ)
    #[must_use]
    pub fn lowered(self, offset: Real) -> Placed {
        let [left, top] = self.origin;
        Placed { origin: [left, top + offset], size: self.size }
    }
}

/// `[left, top, right, bottom]` の長方形の幅と高さ。
///
/// # 契約
/// - 後: 右 − 左と下 − 上 @test(tests::a_placed_rectangle_has_these_edges)
///
/// 篩型で絞らない: どの値でも (引くだけ)
#[must_use]
pub fn extent([left, top, right, bottom]: [Real; 4]) -> [Real; 2] {
    [right - left, bottom - top]
}

/// 色の 0 から 1 の成分を、0 から 255 にする。
///
/// # 契約
/// - 後: 成分ごとに 255 倍 @test(tests::colors_and_opacities_multiply)
///
/// 篩型で絞らない: どの値でも (掛けるだけ)
#[must_use]
pub fn in_bytes(color: [Real; 3]) -> [Real; 3] {
    color.map(|value| value * Real::of(255.0))
}

/// 色の不透明度とブラシの不透明度。
#[derive(Clone, Copy, Debug)]
pub struct Opacity {
    /// 色のアルファ。
    pub alpha: Real,
    /// ブラシの不透明度。
    pub brush: Real,
}

impl Opacity {
    /// 塗るときの不透明度。
    ///
    /// # 契約
    /// - 後: 二つの積 @test(tests::colors_and_opacities_multiply)
    ///
    /// 篩型で絞らない: どの値でも (掛けるだけ)
    #[must_use]
    pub fn both(self) -> Real {
        self.alpha * self.brush
    }
}

/// 字の原点の画素。
#[derive(Clone, Copy, Debug)]
pub struct Pen(pub [i32; 2]);

/// 原点から右と下への一画素の位置。
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// 右へ。
    pub column: i32,
    /// 下へ。
    pub row: i32,
}

/// ビットマップの字の、原点から左と上へのずれ (画素)。
#[derive(Clone, Copy, Debug)]
pub struct Bearing {
    /// 原点から左端まで (右が正)。
    pub left: i32,
    /// 原点から上端まで (上が正)。
    pub top: i32,
}

impl Pen {
    /// ずれ `bearing` の字の左上の画素。
    ///
    /// # 契約
    /// - 後: 横は足し、縦は引く。収まらなければ端の値 @test(tests::a_pen_places_dots)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub const fn corner(self, bearing: Bearing) -> [i32; 2] {
        let [x, y] = self.0;
        [x.saturating_add(bearing.left), y.saturating_sub(bearing.top)]
    }

    /// 原点から `cell` の一画素の長方形 `[left, top, right, bottom]`。
    ///
    /// # 契約
    /// - 後: 幅も高さも 1。収まらなければ端の値 @test(tests::a_pen_places_dots)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub const fn dot(self, cell: Cell) -> [i32; 4] {
        let [x, y] = self.0;
        let (left, top) = (x.saturating_add(cell.column), y.saturating_add(cell.row));
        [left, top, left.saturating_add(1), top.saturating_add(1)]
    }
}

#[cfg(test)]
mod tests;
