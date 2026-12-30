//! 一つの大きさで描いたときの、送り幅と画素の形の決め方。

use super::*;

impl FontFile {
    /// 面 `face` が、字の並びで形か幅を替えるか。
    ///
    /// # 契約
    /// - 後: kern の表があるか、GSUB か GPOS に [`SETTLED`] の他の特徴があるか、表を読めなければ真 @test(the_gothic_faces_do_not_reshape) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn reshapes(&self, face: &Face) -> bool {
        let Some(tables) = tables_at(&self.bytes, face.directory) else { return true };
        let changes = |tag| tables.get(tag).is_some_and(|table| !settled(&table));
        tables.get(*b"kern").is_some() || changes(*b"GSUB") || changes(*b"GPOS")
    }

    /// 面 `face` のグリフ `glyph` の送り幅が大きさに比例し始める em の画素の数 (LTSH の yPels)。
    ///
    /// # 契約
    /// - 拒む: LTSH が無いか、番号のグリフが無ければ `None`
    /// - 後: yPels の値 @test(the_linear_sizes_are_read)
    #[must_use]
    pub fn linear_from(&self, face: &Face, glyph: u16) -> Option<u8> {
        let table = face.linear?;
        if glyph >= (Reader { bytes: &self.bytes }).u16(table.checked_add(2)?)? {
            return None;
        }
        self.bytes.get(table.checked_add(4)?.checked_add(usize::from(glyph))?).copied()
    }

    /// 面 `face` の表 hdmx の、em が `ppem` 画素の大きさのグリフ `glyph` の送り幅 (フォントの作り手が命令で決めた幅を書いた表)。
    ///
    /// # 契約
    /// - 拒む: hdmx が無いか、その大きさの記録が無いか、グリフが記録の外なら `None`
    /// - 後: 記録の送り幅 @test(the_device_widths_are_those_of_windows)
    #[must_use]
    pub fn device_advance(&self, face: &Face, glyph: u16, ppem: u32) -> Option<u8> {
        let table = tables_at(&self.bytes, face.directory)?.position(*b"hdmx")?;
        let reader = Reader { bytes: &self.bytes };
        let records = reader.u16(table.checked_add(2)?)?;
        let size = usize::try_from(reader.u32(table.checked_add(4)?)?).ok()?;
        let record = (0..usize::from(records))
            .filter_map(|index| table.checked_add(8)?.checked_add(index.checked_mul(size)?))
            .find(|&at| self.bytes.get(at).is_some_and(|&have| u32::from(have) == ppem))?;
        let at = usize::from(glyph).checked_add(2).filter(|&at| at < size)?;
        self.bytes.get(record.checked_add(at)?).copied()
    }

    /// 面 `face` のグリフ `glyph` の、glyf の表のバイト。
    ///
    /// # 契約
    /// - 拒む: loca か glyf を読めなければ `None`
    /// - 後: 輪郭の無いグリフは長さ 0 @test(the_outlines_keep_their_control_points)
    pub(super) fn record(&self, face: &Face, glyph: u16) -> Option<&[u8]> {
        let tables = tables_at(&self.bytes, face.directory)?;
        let (loca, glyf) = (tables.get(*b"loca")?, tables.get(*b"glyf")?);
        let index = usize::from(glyph);
        let start = glyph_offset(&loca, index, face.long_offsets)?;
        let end = glyph_offset(&loca, index.checked_add(1)?, face.long_offsets)?;
        glyf.bytes.get(start..end)
    }

    /// 面 `face` のグリフ `glyph` に輪郭があるか。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::record`] の拒むものなら `None`
    /// - 後: 空白の字は偽 @test(sake::guests gdipmeas::the_default_host_matches_windows)
    #[must_use]
    pub fn has_outline(&self, face: &Face, glyph: u16) -> Option<bool> {
        self.record(face, glyph).map(|record| !record.is_empty())
    }

    /// 面 `face` のグリフ `glyph` の字のファイルの中身。
    ///
    /// # 契約
    /// - 拒む: loca か glyf を読めないか、複合のグリフなら `None`
    /// - 後: 箱の左の端と、輪郭ごとの点と命令のバイト。長さ 0 のグリフは左の端が 0 で、輪郭も命令もなし @test(the_outlines_keep_their_control_points)
    pub(super) fn program(&self, face: &Face, glyph: u16) -> Option<Written<'_>> {
        let bytes = self.record(face, glyph)?;
        if bytes.is_empty() {
            return Some(Written { left: 0, contours: Vec::new(), code: &[] });
        }
        let ((left, ..), contours) = outline(bytes)?;
        Some(Written { left, contours, code: instructions(bytes)? })
    }

    /// 面 `face` のグリフ `glyph` の送り幅の両端の横の座標 (em の単位)。`left` は輪郭の箱の左の端。
    ///
    /// # 契約
    /// - 拒む: hmtx に無いグリフなら `None`
    /// - 後: 左の端から hmtx の左の余白だけ左と、そこから送り幅だけ右 @test(the_advance_starts_at_the_left_bearing)
    pub(super) fn sides(&self, face: &Face, glyph: u16, left: i16) -> Option<[i64; 2]> {
        let metrics = tables_at(&self.bytes, face.directory)?.get(*b"hmtx")?;
        let (advance, bearing) = long_metric(metrics, crate::design::Metric { whole: face.advances.len(), index: usize::from(glyph) })?;
        let start = i64::from(left).checked_sub(i64::from(bearing))?;
        Some([start, start.checked_add(i64::from(advance))?])
    }

    /// 面 `face` のグリフ `glyph` の輪郭 (制御点も)。
    ///
    /// # 契約
    /// - 拒む: [`FontFile::program`] の拒むものなら `None`
    /// - 後: 輪郭ごとの点。長さ 0 のグリフは輪郭なし @test(the_outlines_keep_their_control_points)
    #[must_use]
    pub fn contours(&self, face: &Face, glyph: u16) -> Option<Vec<Vec<OutlinePoint>>> {
        self.program(face, glyph).map(|written| written.contours)
    }

    /// 面 `face` に、グリフの命令の前に実行する命令があるか。
    ///
    /// # 契約
    /// - 拒む: 目録を読めなければ `None`
    /// - 後: fpgm か prep の表があれば真 @test(sake::guests gdipstr::the_default_host_matches_windows)
    #[must_use]
    pub fn is_instructed(&self, face: &Face) -> Option<bool> {
        let tables = tables_at(&self.bytes, face.directory)?;
        Some(tables.get(*b"fpgm").is_some() || tables.get(*b"prep").is_some())
    }

    /// 面 `face` のグリフ `glyph` が、送り幅を動かせる命令を持たないか。複合のグリフは全体と全ての部品を調べる。
    ///
    /// # 契約
    /// - 拒む: glyf の表が無い (CFF) か、グリフか部品を読めないか、部品の入れ子が 8 段を越えれば `None`
    /// - 後: 長さ 0 のグリフは真。他は命令のバイトが一つも無いとき真 @test(glyphs_without_instructions_are_plain)
    #[must_use]
    pub fn is_plain_glyph(&self, face: &Face, glyph: u16) -> Option<bool> {
        self.plain_below(face, glyph, 0)
    }

    /// [`FontFile::is_plain_glyph`] の、`depth` 段目の部品。
    fn plain_below(&self, face: &Face, glyph: u16, depth: usize) -> Option<bool> {
        let bytes = self.record(face, glyph)?;
        if bytes.is_empty() {
            return Some(true);
        }
        if bytes.first().is_none_or(|first| *first < 0x80) {
            return instructions(bytes).map(<[u8]>::is_empty);
        }
        (depth < 8).then_some(())?;
        let composite = composite(bytes)?;
        let mut plain = composite.code.is_empty();
        for part in &composite.parts {
            plain = plain && self.plain_below(face, part.glyph, depth.checked_add(1)?)?;
        }
        Some(plain)
    }
}
