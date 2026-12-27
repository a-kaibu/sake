//! usp10 の呼び出しが使う番地・数・長さの計算。

/// SCRIPT_ANALYSIS の先頭の語の、文字の種類の番号のビット。
pub const SCRIPT_BITS: u16 = 0x3FF;

/// 測った幅を一つにまとめて持つグリフの数の、2 の累乗の指数。
const BLOCK_BITS: u32 = 6;

/// SCRIPT_ANALYSIS の先頭の語 `analysis` の文字の種類の番号。
///
/// # 契約
/// - 後: 下の 10 ビット @test(tests::the_script_is_the_low_ten_bits)
///
/// 篩型で絞らない: 語はどの値でも
#[must_use]
pub const fn script_of(analysis: u16) -> u16 {
    analysis & SCRIPT_BITS
}

/// グリフ `glyph` の幅を持つ組の番号。
///
/// # 契約
/// - 後: 64 個ごとに一つ @test(tests::glyphs_are_measured_in_blocks_of_sixty_four)
///
/// 篩型で絞らない: 番号はどの値でも
#[must_use]
pub const fn block_of(glyph: u16) -> u16 {
    glyph >> BLOCK_BITS
}

/// ゲストのメモリの番地。
#[derive(Clone, Copy, Debug)]
pub struct Base(pub u32);

impl Base {
    /// `bytes` だけ後ろの番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを越えれば `None`
    /// - 後: 和 @test(tests::addresses_are_offset_from_their_base)
    ///
    /// 篩型で絞らない: どの値でも (越えれば None)
    #[must_use]
    pub const fn offset(self, bytes: u32) -> Option<u32> {
        self.0.checked_add(bytes)
    }

    /// `units` だけ後ろの番地。32 ビットで折り返す。
    ///
    /// # 契約
    /// - 後: 2^32 を法とする和 @test(tests::addresses_are_offset_from_their_base)
    ///
    /// 篩型で絞らない: どの値でも (折り返す)
    #[must_use]
    pub const fn wrapping(self, units: u32) -> u32 {
        self.0.wrapping_add(units)
    }
}

/// 一まとまりの割り当ての中の、空きを探す升の範囲。
#[derive(Clone, Copy, Debug)]
pub struct Cells {
    /// 割り当ての先頭の番地。
    pub base: u32,
    /// 初めの升の、先頭からの位置。
    pub first: u32,
    /// 升の終わりの、先頭からの位置。
    pub end: u32,
}

impl Cells {
    /// 16 バイトごとの升の番地を前から。32 ビットを越える升は出さない。
    ///
    /// # 契約
    /// - 後: `first` から 16 ずつ、`end` の手前まで @test(tests::cells_are_sixteen_apart)
    ///
    /// 篩型で絞らない: どの値でも (越えれば出さない)
    pub fn addresses(self) -> impl Iterator<Item = u32> {
        (self.first..self.end).step_by(16).filter_map(move |at| self.base.checked_add(at))
    }
}

/// `count` 個の `N` バイトの値のバイト数。
///
/// # 契約
/// - 拒む: `usize` を越えれば `None`
/// - 後: 積 @test(tests::lengths_are_counted)
///
/// 篩型で絞らない: どの値でも (越えれば None)
#[must_use]
pub fn array_len<const N: usize>(count: u32) -> Option<usize> {
    usize::try_from(count).ok()?.checked_mul(N)
}

/// グリフ `count` 個の位置のずれ (GOFFSET) の、座標の数。
///
/// # 契約
/// - 拒む: 32 ビットを越えれば `None`
/// - 後: 2 倍 @test(tests::lengths_are_counted)
///
/// 篩型で絞らない: どの値でも (越えれば None)
#[must_use]
pub const fn coordinates(count: u32) -> Option<u32> {
    count.checked_mul(2)
}

/// グリフ `count` 個の位置のずれ (GOFFSET) のバイト数。
///
/// # 契約
/// - 後: 8 倍。越えれば最大の値 @test(tests::lengths_are_counted)
///
/// 篩型で絞らない: どの値でも (止める)
#[must_use]
pub const fn offsets_len(count: usize) -> usize {
    count.saturating_mul(8)
}

/// 送り幅の合計。
///
/// # 契約
/// - 拒む: 途中で 32 ビットを越えれば `None`
/// - 後: 和 @test(tests::widths_add_up)
///
/// 篩型で絞らない: どの幅でも (越えれば None)
#[must_use]
pub fn total(steps: &[i32]) -> Option<i32> {
    steps.iter().try_fold(0i32, |sum, step| sum.checked_add(*step))
}

/// 位置 `left` から送り幅 `steps` だけ進んだ位置。
///
/// # 契約
/// - 拒む: 32 ビットを越えれば `None`
/// - 後: `left` と合計の和 @test(tests::widths_add_up)
///
/// 篩型で絞らない: どの値でも (越えれば None)
#[must_use]
pub fn advanced(left: i32, steps: &[i32]) -> Option<i32> {
    left.checked_add(total(steps)?)
}

/// 描く文字列の左上と高さと、選んだ文字の列の両端。
#[derive(Clone, Copy, Debug)]
pub struct Selection {
    /// 文字列の左上。
    pub origin: [i32; 2],
    /// 文字列の高さ。
    pub height: i32,
    /// 左上からの、選んだ列の左端と右端。
    pub columns: [i64; 2],
}

impl Selection {
    /// 選んだ列の長方形 `[left, top, right, bottom]`。
    ///
    /// # 契約
    /// - 後: 横は左端に列の両端を、下は上端に高さを足す @test(tests::a_selection_covers_its_columns)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub fn edges(self) -> [i64; 4] {
        let ([x, y], [start, end]) = (self.origin, self.columns);
        let (left, top) = (i64::from(x), i64::from(y));
        [left.saturating_add(start), top, left.saturating_add(end), top.saturating_add(i64::from(self.height))]
    }
}

/// 収めた文字の数。
#[derive(Clone, Copy, Debug)]
pub struct Kept(pub usize);

impl Kept {
    /// 文字 `at` から始まる部分の、収まる文字の数。
    ///
    /// # 契約
    /// - 後: 収めた数から `at` を引く。引けなければ 0 @test(tests::kept_characters_are_counted)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub const fn room_from(self, at: usize) -> usize {
        self.0.saturating_sub(at)
    }

    /// 収めなかった文字 `at` の前 (`trailing` なら後ろ) までの、収めなかった文字の数。
    ///
    /// # 契約
    /// - 後: `at` から収めた数を引き、後ろなら 1 を足す @test(tests::kept_characters_are_counted)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub const fn dropped_before(self, at: usize, trailing: bool) -> usize {
        let past = at.saturating_sub(self.0);
        if trailing { past.saturating_add(1) } else { past }
    }
}

/// 収める幅と、使った幅。
#[derive(Clone, Copy, Debug)]
pub struct Width {
    /// 収める幅。
    pub room: i32,
    /// 使った幅。
    pub used: i32,
}

impl Width {
    /// 余った幅。
    ///
    /// # 契約
    /// - 後: 差。越えれば端の値 @test(tests::widths_add_up)
    ///
    /// 篩型で絞らない: どの値でも (止める)
    #[must_use]
    pub const fn slack(self) -> i32 {
        self.room.saturating_sub(self.used)
    }
}

#[cfg(test)]
mod tests;
