//! 字の番号の字: GetGlyphOutline の形式の番号の分け方と、灰色の滑らかさの字を描く濃さ。
//!
//! Windows (guest/glyphindex.golden) で測った。

#[cfg(test)]
mod tests;

/// GGO_GLYPH_INDEX: 文字の代わりにグリフの番号を渡す。
const GLYPH_INDEX: u32 = 0x80;

/// 16 の標本のうち塗る数ごとの、白で黒に描いた字の画素の濃さ (ExtTextOutW の ANTIALIASED_QUALITY)。
const GRAYS: [u8; 17] = [0, 0, 104, 124, 140, 154, 167, 178, 189, 199, 208, 217, 225, 233, 240, 248, 255];

/// GetGlyphOutline の形式の番号の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// GGO_GLYPH_INDEX を除いた番号。
    pub form: u32,
    /// 文字の引数がグリフの番号か。
    pub indexed: bool,
}

impl Format {
    /// 渡された形式の番号を分ける。
    ///
    /// # 契約
    /// - 後: GGO_GLYPH_INDEX のビットと残り @test(the_glyph_index_bit_is_split_off)
    #[must_use]
    pub const fn of(asked: u32) -> Format {
        Format { form: asked & !GLYPH_INDEX, indexed: asked & GLYPH_INDEX != 0 }
    }
}

/// 16 の標本のうち `covered` を塗る画素の、白で黒に描いた濃さ。
///
/// # 契約
/// - 後: 標本の数が増えれば濃さは減らず、0 と 1 は 0、16 以上は 255 @test(the_gray_grows_with_the_coverage)
#[must_use]
pub fn gray(covered: u8) -> u8 {
    GRAYS.get(usize::from(covered)).copied().unwrap_or(u8::MAX)
}
