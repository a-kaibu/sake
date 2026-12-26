//! 埋め込みビットマップの字 (EBLC・EBDT)。面が大きさ (ppem) ごとに持つ白黒の点の像を読む。
//!
//! MS Gothic の仲間は 7 から 22 画素までの像を持ち、Windows はその大きさでは輪郭を走査変換せず、像の点をそのまま文字の色で置く
//! (Windows 実機 guest/strikes.golden)。表の形は OpenType の仕様 (Microsoft Learn の EBLC と EBDT) に従う: EBLC は大きさごとの
//! 見出し (BitmapSize、48 バイト) と、グリフの範囲ごとの索引の表 (IndexSubTable)、EBDT は像。

use super::ttf::Reader;

/// 像を引けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeError {
    /// その大きさの白黒の像が無い。
    NoStrike,
    /// その大きさの像はあるが、グリフの像が無い。
    NoGlyph,
    /// 表が切れているか、読み方を持たない形の像。
    Unreadable,
}

/// 字形の中の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dot {
    /// 列。
    pub x: u8,
    /// 行。
    pub y: u8,
}

/// 一つのグリフの像。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dots {
    /// 横の点の数。
    pub width: u8,
    /// 縦の点の数。
    pub height: u8,
    /// ペンの位置から像の左端まで (horiBearingX)。
    pub left: i8,
    /// 基準の線から像の上端まで (horiBearingY、上が正)。
    pub top: i8,
    /// 送り幅 (horiAdvance)。
    pub advance: u8,
    /// 点の並び (行の間を詰めたビットの列、上の行の左から、上位のビットから)。
    bits: Vec<u8>,
}

impl Dots {
    /// 像の (`x`, `y`) の点が灯っているか。
    ///
    /// # 契約
    /// - 後: 像の中で、行の間を詰めたビットの列の y × 幅 + x 番目が 1 なら真、像の外は偽 @kani(gdi_strike_bit_place) @test(the_strike_dots_are_read_like_the_font_tables)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は偽)
    #[must_use]
    pub fn lit(&self, dot: Dot) -> bool {
        if dot.x >= self.width || dot.y >= self.height {
            return false;
        }
        let (byte, mask) = bit_place(self.width, dot);
        self.bits.get(byte).is_some_and(|bits| bits & mask != 0)
    }

    /// 太字の合成: 像と、右へ 1 ずらした像を重ねた、1 広い像 (日本語版 Windows 808 の guest/wizpaint.ja-golden の title: 16 画素の太字)。
    ///
    /// # 契約
    /// - 拒む: 幅を 1 広げられなければ `None`
    /// - 後: (x, y) が灯るのは、元の像の (x, y) か (x - 1, y) が灯るとき。送り幅は元のまま @test(the_bold_dots_are_struck_twice)
    #[must_use]
    pub fn struck_twice(&self) -> Option<Dots> {
        let width = self.width.checked_add(1)?;
        let len = usize::from(width).checked_mul(usize::from(self.height))?.div_ceil(8);
        let mut bold = Dots { width, bits: vec![0; len], ..*self };
        for y in 0..self.height {
            for x in 0..width {
                if self.lit(Dot { x, y }) || x.checked_sub(1).is_some_and(|before| self.lit(Dot { x: before, y })) {
                    let (byte, mask) = bit_place(width, Dot { x, y });
                    *bold.bits.get_mut(byte)? |= mask;
                }
            }
        }
        Some(bold)
    }

    /// 灯った点のある列の範囲: ペンの位置から左端までと、列の数。灯った点が無ければ像の全体。
    ///
    /// 全ての字に同じ大きさの升を使う像は、升の縁に空いた列を持つ。
    ///
    /// # 契約
    /// - 後: 両端の列には灯った点があり、外の列には無い @test(the_inked_columns_leave_out_the_empty_edges) @test(sake::guests textwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub fn inked(&self) -> (i32, i32) {
        let filled = |x: &u8| (0..self.height).any(|y| self.lit(Dot { x: *x, y }));
        let (left, width) = match ((0..self.width).find(&filled), (0..self.width).rev().find(&filled)) {
            (Some(first), Some(last)) => (i32::from(first), i32::from(last).saturating_sub(i32::from(first)).saturating_add(1)),
            _ => (0, i32::from(self.width)),
        };
        (i32::from(self.left).saturating_add(left), width)
    }
}

/// 幅 `width` の像の (`x`, `y`) の点の、行の間を詰めたビットの列での (バイトの番号、そのバイトの中の印)。
///
/// # 契約
/// - 後: y × 幅 + x を 8 で割った商と、上位から余りの番号の一つのビット @kani(gdi_strike_bit_place)
///
/// 篩型で絞らない: 位置はどの値でも (255 × 255 + 255 は 32 ビットに収まる)
#[must_use]
pub fn bit_place(width: u8, Dot { x, y }: Dot) -> (usize, u8) {
    let [width, x, y] = [width, x, y].map(usize::from);
    let at = y.wrapping_mul(width).wrapping_add(x);
    (at >> 3, 0x80 >> (at & 7))
}

/// 面の埋め込みビットマップの表 (無い面は空)。TrueType の集まりの面は同じ表を指すことが多い。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Strikes {
    /// EBLC (像の場所)。
    pub places: Vec<u8>,
    /// EBDT (像)。
    pub images: Vec<u8>,
}

/// BitmapSize の長さ。
const SIZE_LEN: usize = 48;
/// EBLC の見出しの長さ。
const HEADER_LEN: usize = 8;
/// bigGlyphMetrics の長さ。
const METRICS_LEN: usize = 8;

/// 像の寸法 (bigGlyphMetrics の横書きの欄)。
///
/// # 契約
/// - 拒む: 8 バイトを読めなければ `None`
/// - 後: 高さ・幅・horiBearingX・horiBearingY・horiAdvance の順に読んだ、点の無い像 @test(the_strike_dots_are_read_like_the_font_tables)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn big_metrics(bytes: &[u8], at: usize) -> Option<Dots> {
    let &[height, width, left, top, advance, _, _, _] = bytes.get(at..at.checked_add(METRICS_LEN)?)?.first_chunk::<METRICS_LEN>()?;
    Some(Dots { width, height, left: left.cast_signed(), top: top.cast_signed(), advance, bits: Vec::new() })
}

/// グリフの像の、EBDT の中の場所。
struct Place {
    /// EBDT の頭からの位置。
    offset: usize,
    /// 全てのグリフに共通の寸法 (像に寸法を書かない形式 5)。書く形式 7 は `None`。
    shared: Option<Dots>,
}

/// 索引でグリフを探した答え。
enum Found {
    /// 像の場所。
    At(Place),
    /// 索引に無いか、像の長さが 0。
    Nothing,
}

impl Strikes {
    /// 大きさ `ppem` のグリフ `glyph` の像。
    ///
    /// # 契約
    /// - 拒む: 縦横が `ppem` の白黒 (1 ビット) の見出しが無ければ `NoStrike`、索引に無いグリフは `NoGlyph`、表が切れているか、索引の形式が 2 から 5 と
    ///   像の形式が 5 (共通の寸法) と 7 (像ごとの大きい寸法) の組でなければ `Unreadable`
    /// - 後: 像の寸法と点 @test(the_strike_dots_are_read_like_the_font_tables)
    ///
    /// 篩型で絞らない: 大きさと番号はどの値でも (表を引くだけ)
    pub fn dots(&self, ppem: u32, glyph: u16) -> Result<Dots, StrikeError> {
        let size = self.size(ppem).ok_or(StrikeError::NoStrike)?;
        match self.place(size, glyph).ok_or(StrikeError::Unreadable)? {
            Found::At(place) => self.image(place).ok_or(StrikeError::Unreadable),
            Found::Nothing => Err(StrikeError::NoGlyph),
        }
    }

    /// 大きさ `ppem` の見出しの位置。
    ///
    /// # 契約
    /// - 拒む: 縦横が `ppem` で白黒の見出しが無ければ `None`
    /// - 後: 最初に合う BitmapSize の位置 @test(the_strike_dots_are_read_like_the_font_tables)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    fn size(&self, ppem: u32) -> Option<usize> {
        let table = Reader { bytes: &self.places };
        let count = usize::try_from(table.u32(4)?).ok()?;
        for index in 0..count {
            let at = index.checked_mul(SIZE_LEN)?.checked_add(HEADER_LEN)?;
            let &[across, down, depth] = self.places.get(at.checked_add(44)?..at.checked_add(47)?)?.first_chunk::<3>()?;
            if u32::from(across) == ppem && u32::from(down) == ppem && depth == 1 {
                return Some(at);
            }
        }
        None
    }

    /// 見出し `size` の中のグリフ `glyph` の像の場所 (無いグリフは [`Found::Nothing`])。
    ///
    /// # 契約
    /// - 拒む: 表が切れているか、索引と像の形式を読めなければ `None`
    /// - 後: グリフを含む索引の表の指す場所。どの索引にも無いか、像の長さが 0 なら [`Found::Nothing`] @test(the_strike_dots_are_read_like_the_font_tables)
    ///
    /// 篩型で絞らない: 位置と番号はどの値でも (表の外は `None`)
    fn place(&self, size: usize, glyph: u16) -> Option<Found> {
        let table = Reader { bytes: &self.places };
        let array = usize::try_from(table.u32(size)?).ok()?;
        let count = usize::try_from(table.u32(size.checked_add(8)?)?).ok()?;
        for index in 0..count {
            let entry = array.checked_add(index.checked_mul(8)?)?;
            let first = table.u16(entry)?;
            if glyph < first || glyph > table.u16(entry.checked_add(2)?)? {
                continue;
            }
            let header = array.checked_add(usize::try_from(table.u32(entry.checked_add(4)?)?).ok()?)?;
            let within = usize::from(glyph.checked_sub(first)?);
            if let Found::At(place) = self.indexed(header, within, glyph)? {
                return Some(Found::At(place));
            }
        }
        Some(Found::Nothing)
    }

    /// 索引の表 `header` の、範囲の `within` 番目のグリフ `glyph` の像の場所。
    ///
    /// # 契約
    /// - 拒む: 表が切れているか、索引の形式 (2・5 は像の形式 5、3・4 は像の形式 7) を読めなければ `None`
    /// - 後: 形式 2 と 3 は番号の順、形式 4 と 5 は番号の並びから探した場所。並びに無いか、長さ 0 なら [`Found::Nothing`] @test(the_strike_dots_are_read_like_the_font_tables)
    ///
    /// 篩型で絞らない: 位置と番号はどの値でも (表の外は `None`)
    fn indexed(&self, header: usize, within: usize, glyph: u16) -> Option<Found> {
        let table = Reader { bytes: &self.places };
        let word = |at: usize| usize::try_from(table.u32(at)?).ok();
        let base = word(header.checked_add(4)?)?;
        let body = header.checked_add(HEADER_LEN)?;
        match (table.u16(header)?, table.u16(header.checked_add(2)?)?) {
            (2, 5) => {
                let offset = base.checked_add(word(body)?.checked_mul(within)?)?;
                Some(Found::At(Place { offset, shared: Some(big_metrics(&self.places, body.checked_add(4)?)?) }))
            }
            (3, 7) => {
                let at = body.checked_add(within.checked_mul(2)?)?;
                let (start, end) = (table.u16(at)?, table.u16(at.checked_add(2)?)?);
                Some(if start == end { Found::Nothing } else { Found::At(Place { offset: base.checked_add(usize::from(start))?, shared: None }) })
            }
            (4, 7) => {
                for index in 0..word(body)? {
                    let at = body.checked_add(4)?.checked_add(index.checked_mul(4)?)?;
                    if table.u16(at)? == glyph {
                        let offset = base.checked_add(usize::from(table.u16(at.checked_add(2)?)?))?;
                        return Some(Found::At(Place { offset, shared: None }));
                    }
                }
                Some(Found::Nothing)
            }
            (5, 5) => {
                let shared = big_metrics(&self.places, body.checked_add(4)?)?;
                let list = body.checked_add(4)?.checked_add(METRICS_LEN)?;
                for index in 0..word(list)? {
                    if table.u16(list.checked_add(4)?.checked_add(index.checked_mul(2)?)?)? == glyph {
                        let offset = base.checked_add(word(body)?.checked_mul(index)?)?;
                        return Some(Found::At(Place { offset, shared: Some(shared) }));
                    }
                }
                Some(Found::Nothing)
            }
            _ => None,
        }
    }

    /// 場所 `place` の像。
    ///
    /// # 契約
    /// - 拒む: EBDT が切れていれば `None`
    /// - 後: 寸法 (共通か、像の頭の大きい寸法) と、続く高さ × 幅のビット @test(the_strike_dots_are_read_like_the_font_tables)
    fn image(&self, place: Place) -> Option<Dots> {
        let (metrics, at) = match place.shared {
            Some(shared) => (shared, place.offset),
            None => (big_metrics(&self.images, place.offset)?, place.offset.checked_add(METRICS_LEN)?),
        };
        let len = usize::from(metrics.width).checked_mul(usize::from(metrics.height))?.div_ceil(8);
        Some(Dots { bits: self.images.get(at..at.checked_add(len)?)?.to_vec(), ..metrics })
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
