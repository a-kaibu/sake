//! GetFontData と GetFontUnicodeRanges の長さの規則。

#[cfg(kani)]
mod proofs;

/// 表の読み出しの頼み: 表の長さ `len`、読み始める位置 `offset`、頼んだ大きさ `size`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 表の長さ。
    pub len: usize,
    /// 読み始める位置。
    pub offset: usize,
    /// 頼んだ大きさ。
    pub size: usize,
}

/// 長さ `len` の表の、`offset` からの `size` バイト (`whole` なら残りの全部) の数。
///
/// # 契約
/// - 拒む: 表の終わりを過ぎる位置なら `None`
/// - 後: 残りと頼んだ長さの小さい方 @kani(gdi_font_data_share) @test(sake::guests texttable::the_default_host_matches_windows)
#[must_use]
pub fn share(Part { len, offset, size }: Part, whole: bool) -> Option<usize> {
    let rest = len.checked_sub(offset)?;
    Some(if whole { rest } else { rest.min(size) })
}

/// 字の範囲ごとの字の数 `counts` から作る GLYPHSET の前の 4 語。
///
/// # 契約
/// - 拒む: 長さか字の数が 32 ビットに収まらなければ `None`
/// - 後: 長さ (16 バイトと、範囲ごとに 4 バイト)、旗 0、字の数の和、範囲の数 @kani(gdi_glyph_set) @test(sake::guests texttable::the_default_host_matches_windows)
#[must_use]
pub fn glyph_set(counts: impl IntoIterator<Item = u16>) -> Option<[u32; 4]> {
    let (mut count, mut glyphs) = (0u32, 0u32);
    for many in counts {
        count = count.checked_add(1)?;
        glyphs = glyphs.checked_add(u32::from(many))?;
    }
    let size = count.checked_mul(4)?.checked_add(16)?;
    Some([size, 0, glyphs, count])
}
