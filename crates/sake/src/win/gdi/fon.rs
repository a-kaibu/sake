//! .fon (NE のラスタフォント) の読み出し — 実機の System フォントの裏付け。
//! cp932 の実機でメモリ DC の既定フォント (System・高さ 18・ascent 16) が描く画素は
//! `C:\Windows\Fonts\jvgasys.fon` のビットマップと一致する (sysdraw プローブの測定。
//! AGENTS.md の「既定フォント (System) の裏付け」節)。構造は v2 のラスタフォント:
//! NE のリソーステーブルから RT_FONT (0x8008) を辿り、118 バイトのヘッダの後に
//! 文字ごとの (幅 u16・オフセット u16 — リソース内の絶対位置) の対が並び、ビットマップは
//! グリフごと連続で行優先・MSB ファースト (行のバイト数は ceil(width/8))。

/// v2 のラスタフォントの面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RasterFont {
    /// セルの高さ (実機の tmHeight — System は 18)。
    pub height: i64,
    /// ベースライン (実機の tmAscent — System は 16)。
    pub ascent: i64,
    /// 最初の文字の番号。
    first: u8,
    /// 文字ごとの幅とビットマップ (行優先・MSB ファースト。行は ceil(width/8) バイト)。
    glyphs: Vec<Glyph>,
}

/// ひとつのグリフ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Glyph {
    /// 進みの幅 (実機の文字の幅と一致する)。
    width: u16,
    /// 行優先のビットマップ (行ごとに ceil(width/8) バイト、MSB ファースト)。
    rows: Vec<u8>,
}

/// u16 を読む (LE)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 2 バイト読めれば値、外なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn u16le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*bytes.get(at)?, *bytes.get(at.checked_add(1)?)?]))
}

/// u32 を読む (LE)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 4 バイト読めれば値、外なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn u32le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*bytes.get(at)?, *bytes.get(at.checked_add(1)?)?, *bytes.get(at.checked_add(2)?)?, *bytes.get(at.checked_add(3)?)?]))
}

/// NE のリソーステーブルから最初の RT_FONT (0x8008) のバイト列を取り出す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: NE で RT_FONT があればそのバイト列 (shift で伸ばす)。無ければ `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn font_resource(file: &[u8]) -> Option<&[u8]> {
    if file.first() != Some(&b'M') || file.get(1) != Some(&b'Z') {
        return None;
    }
    let ne = usize::try_from(u32le(file, 0x3c)?).ok()?;
    if file.get(ne) != Some(&b'N') || file.get(ne.checked_add(1)?) != Some(&b'E') {
        return None;
    }
    let mut at = ne.checked_add(usize::from(u16le(file, ne.checked_add(0x24)?)?))?;
    let shift = u32::from(u16le(file, at)?);
    at = at.checked_add(2)?;
    loop {
        let rtype = u16le(file, at)?;
        if rtype == 0 {
            return None;
        }
        let count = usize::from(u16le(file, at.checked_add(2)?)?);
        for index in 0..count {
            let entry = at.checked_add(8)?.checked_add(index.checked_mul(12)?)?;
            let offset = usize::try_from(u32::from(u16le(file, entry)?) << shift).ok()?;
            let length = usize::try_from(u32::from(u16le(file, entry.checked_add(2)?)?) << shift).ok()?;
            if rtype == 0x8008 {
                return file.get(offset..offset.checked_add(length)?);
            }
        }
        at = at.checked_add(8)?.checked_add(count.checked_mul(12)?)?;
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: NE の v2 ラスタフォントなら読んだ面、違えば `None` @test(parses_the_system_font)
/// - 変える: なし
/// - 失敗: 何も変えない @test(parses_the_system_font)
pub fn parse(file: &[u8]) -> Option<RasterFont> {
    let font = font_resource(file)?;
    // ヘッダは 118 バイト: 0-1 dfVersion (0x200)・6-65 copyright・66 dfType (0 はラスタ)・
    // 70 dfVertRes・74 dfAscent・85 dfCharSet・88 dfPixHeight (u16)・95 dfFirstChar・96 dfLastChar。
    if u16le(font, 0)? != 0x200 || u16le(font, 66)? != 0 {
        return None;
    }
    let height = i64::from(u16le(font, 88)?);
    let ascent = i64::from(u16le(font, 74)?);
    let first = *font.get(95)?;
    let last = *font.get(96)?;
    let count = usize::from(last.checked_sub(first)?).checked_add(1)?;
    let mut glyphs = Vec::with_capacity(count);
    for index in 0..count {
        let entry = 118usize.checked_add(index.checked_mul(4)?)?;
        let width = u16le(font, entry)?;
        let offset = usize::try_from(u32::from(u16le(font, entry.checked_add(2)?)?)).ok()?;
        let row = usize::from(width).checked_add(7)? / 8;
        let size = row.checked_mul(usize::try_from(height).ok()?)?;
        let rows = font.get(offset..offset.checked_add(size)?)?.to_vec();
        glyphs.push(Glyph { width, rows });
    }
    Some(RasterFont { height, ascent, first, glyphs })
}

impl RasterFont {
    /// 文字の進みの幅。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 文字があれば幅、無ければ 0 @test(parses_the_system_font)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(parses_the_system_font)
    pub fn width(&self, cp: u32) -> i64 {
        self.glyph(cp).map_or(0, |glyph| i64::from(glyph.width))
    }

    /// 文字のグリフ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: バイトの範囲の文字ならグリフ、外なら `None`
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn glyph(&self, cp: u32) -> Option<&Glyph> {
        let byte = u8::try_from(cp).ok()?;
        let index = usize::from(byte.checked_sub(self.first)?);
        self.glyphs.get(index)
    }

    /// 文字の画素: (i, j) — i は左からの列、j はベースラインからの高さ (上が正)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 文字があれば灯っている画素の列 (j は ascent−1−行)。無ければ `None` @test(parses_the_system_font)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(parses_the_system_font)
    pub fn pixels(&self, cp: u32) -> Option<Vec<(i64, i64)>> {
        let glyph = self.glyph(cp)?;
        let row_bytes = usize::from(glyph.width).checked_add(7)? / 8;
        let height = usize::try_from(self.height).ok()?;
        let mut out = Vec::new();
        for y in 0..height {
            for x in 0..usize::from(glyph.width) {
                let byte = *glyph.rows.get(y.checked_mul(row_bytes)?.checked_add(x / 8)?)?;
                if byte & (0x80 >> (x % 8)) != 0 {
                    out.push((i64::try_from(x).ok()?, self.ascent.checked_sub(1)?.checked_sub(i64::try_from(y).ok()?)?));
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    /// jvgasys.fon の 'a' (実機で描いた画素と一致することが確かめてある) を読む。
    #[test]
    fn parses_the_system_font() {
        let mut host = crate::host::native::NativeHost::new(std::path::PathBuf::from("."));
        let Some(bytes) = crate::host::SystemFonts::system_font_file(&mut host, "jvgasys.fon") else {
            return; // フォントの無い機械では何も確かめない
        };
        let font = super::parse(&bytes).expect("jvgasys.fon は v2 のラスタフォント");
        assert_eq!(font.height, 18);
        assert_eq!(font.ascent, 16);
        assert_eq!(font.width(u32::from(b'a')), 8);
        let pixels = super::RasterFont::pixels(&font, u32::from(b'a')).unwrap();
        // 実機の描画の行 6: 列 2,3,4,5 が灯る (sysdraw プローブ)。
        for x in 2..=5i64 {
            assert!(pixels.contains(&(x, 16 - 1 - 6)), "row6 col{x}");
        }
        assert!(!pixels.contains(&(0, 16 - 1 - 6)));
        // 行 11: 列 1 と 6。
        assert!(pixels.contains(&(1, 16 - 1 - 11)));
        assert!(pixels.contains(&(6, 16 - 1 - 11)));
        assert!(!pixels.contains(&(2, 16 - 1 - 11)));
    }
}
