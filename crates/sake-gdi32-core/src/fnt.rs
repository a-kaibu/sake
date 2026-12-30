//! 点の文字のフォント (FNT の資源) の読み方。
//!
//! 形は Microsoft の「Font-File Format」(Windows 3.x の版 0x200) に従う: 118 バイトの見出し、文字ごとの幅と像の位置の表、像。像は 8 画素の
//! 幅の列ごとに、上の行から並ぶ。資源を .fon のファイルから取り出すのは `sake-gdi32` の `text::raster`。

#[cfg(kani)]
mod slot_proofs;

use sake_save::Save;

use crate::letters::Corner;

#[cfg(test)]
mod tests;

/// 読む FNT の版 (Windows 2.x と 3.x の点の文字)。
const VERSION: u16 = 0x200;
/// 文字の表の始まり。
const TABLE: usize = 118;
/// 文字の表の一行のバイト数 (幅と像の位置)。
const ROW: usize = 4;
/// 像の列の幅 (画素)。
const COLUMN: usize = 8;

/// 一つの字。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Letter {
    /// 送り幅。
    pub width: u16,
    /// 灯す点の (左からの列, 上からの行)。
    pub lit: Vec<(i64, i64)>,
}

/// FNT の資源の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fnt {
    /// 書体の名前。
    pub face: Vec<u8>,
    /// TEXTMETRICA の 11 個の LONG。
    pub longs: [i64; 11],
    /// TEXTMETRICA の後ろの 9 バイト (最初・最後・既定・区切りの字、斜体、下線、打ち消し線、ピッチと族、文字集合)。
    pub tail: [u8; 9],
    /// 最初の字から最後の字まで。
    pub letters: Vec<Letter>,
}

/// FNT の見出しの欄を読むもの。
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    /// 位置 `at` の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: そのバイト @test(a_resource_reads_back_what_was_written)
    fn byte(&self, at: usize) -> Option<u8> {
        self.0.get(at).copied()
    }

    /// 位置 `at` からの 2 バイト (リトルエンディアン)。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: その値 @test(a_resource_reads_back_what_was_written)
    fn word(&self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte(at)?, self.byte(at.checked_add(1)?)?]))
    }

    /// 位置 `at` からの 4 バイト (リトルエンディアン) の番地。
    ///
    /// # 契約
    /// - 拒む: 資源の外なら `None`
    /// - 後: その値 @test(a_resource_reads_back_what_was_written)
    fn place(&self, at: usize) -> Option<usize> {
        let (low, high) = (self.word(at)?, self.word(at.checked_add(2)?)?);
        usize::try_from(u32::from(high) << 16 | u32::from(low)).ok()
    }

    /// 文字の表の `row` 行目の字。像の高さは `height`。
    ///
    /// # 契約
    /// - 拒む: 表か像が資源の外なら `None`
    /// - 後: 幅と、その幅の中の灯った点 @test(a_resource_reads_back_what_was_written) @test(sake::guests stockfont::the_default_host_matches_windows)
    fn letter(&self, row: usize, height: u16) -> Option<Letter> {
        let entry = row.checked_mul(ROW)?.checked_add(TABLE)?;
        let (width, start) = (self.word(entry)?, usize::from(self.word(entry.checked_add(2)?)?));
        let mut lit = Vec::new();
        for column in 0..width {
            let (strip, bit) = (usize::from(column).checked_div(COLUMN)?, column % 8);
            let top = strip.checked_mul(usize::from(height))?.checked_add(start)?;
            for line in 0..height {
                if self.byte(top.checked_add(usize::from(line))?)? & 0x80 >> bit != 0 {
                    lit.push((i64::from(column), i64::from(line)));
                }
            }
        }
        Some(Letter { width, lit })
    }
}

/// FNT の資源 `resource` を読む。
///
/// # 契約
/// - 拒む: 版が違うか、線の文字か、切れていれば `None`
/// - 後: 見出しの寸法と、最初から最後までの字 @test(a_resource_reads_back_what_was_written) @test(another_version_or_a_stroked_font_is_refused) @test(sake::guests stockfont::the_default_host_matches_windows)
#[must_use]
pub fn parse(resource: &[u8]) -> Option<Fnt> {
    let fields = Fields(resource);
    // dfType の最下位のビットは線の文字。
    if fields.word(0)? != VERSION || fields.word(66)? & 1 != 0 {
        return None;
    }
    let word = |at: usize| fields.word(at).map(i64::from);
    let (height, ascent) = (fields.word(88)?, word(74)?);
    let descent = i64::from(height).checked_sub(ascent)?;
    let longs = [i64::from(height), ascent, descent, word(76)?, word(78)?, word(91)?, word(93)?, word(83)?, 0, word(72)?, word(70)?];
    let (first, last) = (fields.byte(95)?, fields.byte(96)?);
    // 既定の字と区切りの字は、最初の字からの番号で書いてある。
    let (default, space) = (first.checked_add(fields.byte(97)?)?, first.checked_add(fields.byte(98)?)?);
    let tail = [first, last, default, space, fields.byte(80)?, fields.byte(81)?, fields.byte(82)?, fields.byte(90)?, fields.byte(85)?];
    let name = fields.0.get(fields.place(105)?..)?;
    let face = name.get(..name.iter().position(|byte| *byte == 0)?)?.to_vec();
    let letters = (0..=usize::from(last.checked_sub(first)?)).map(|row| fields.letter(row, height)).collect::<Option<Vec<Letter>>>()?;
    Some(Fnt { face, longs, tail, letters })
}

/// 行の上の高さが `ascent` のときの、像の角 `corner` の像の一番上の行。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: `ascent` から基準の線の上の高さを引いた行 @test(a_bitmap_starts_below_the_ascent)
#[must_use]
pub fn top_row(ascent: i64, corner: Corner) -> Option<i64> {
    ascent.checked_sub(i64::from(corner.top))
}

/// 表の最初の字 `first` と、引くバイト `byte`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// 表の最初の字。
    pub first: u8,
    /// 引くバイト。
    pub byte: u8,
}

impl Slot {
    /// 表の中の位置。
    ///
    /// # 契約
    /// - 拒む: 最初の字より前なら `None`
    /// - 後: `byte` - `first` @kani(gdi_fnt_slot) @test(sake::guests stockfont::the_default_host_matches_windows)
    #[must_use]
    pub fn index(self) -> Option<usize> {
        self.byte.checked_sub(self.first).map(usize::from)
    }
}
