//! 表 VDMX: 装置の画素で決めた、大きさごとの基線から上と下の画素の数。

use super::{Face, FontFile};
use crate::ttf::{Reader, tables_at};

/// 正の lfHeight の字の大きさの決まりを測った、行の高さの上限 (guest/fontcell.golden)。
const MEASURED_CELL: u32 = 120;

/// VDMX の一つの大きさの記録。
#[derive(Clone, Copy)]
struct Rows {
    /// em の画素の数。
    ppem: u16,
    /// 基線から上の画素の数。
    above: u16,
    /// 基線から下の画素の数。
    below: u16,
}

impl Rows {
    /// 行の高さ。
    fn line(self) -> u32 {
        u32::from(self.above).saturating_add(u32::from(self.below))
    }
}

impl FontFile {
    /// 面 `face` の表 VDMX の、縦横比が 1:1 の装置の記録 (大きさの小さい順)。
    ///
    /// # 契約
    /// - 拒む: VDMX が無いか、1:1 の組が無ければ `None`
    /// - 後: 値が負の向きの記録を除いた記録 @test(the_device_rows_are_those_of_windows)
    fn device_records(&self, face: &Face) -> Option<Vec<Rows>> {
        let table = tables_at(&self.bytes, face.directory)?.position(*b"VDMX")?;
        let reader = Reader { bytes: &self.bytes };
        let ratios = usize::from(reader.u16(table.checked_add(4)?)?);
        let ratio = (0..ratios).find(|&index| {
            let at = index.checked_mul(4).and_then(|at| table.checked_add(6)?.checked_add(at));
            // xRatio、yStartRatio、yEndRatio。全て 0 はどの縦横比にも当たる組。
            at.and_then(|at| self.bytes.get(at.checked_add(1)?..at.checked_add(4)?))
                .is_some_and(|ratio| matches!(*ratio, [0, 0, 0]) || matches!(*ratio, [1, start, end] if start <= 1 && end >= 1))
        })?;
        let offset = table.checked_add(6)?.checked_add(ratios.checked_mul(4)?)?.checked_add(ratio.checked_mul(2)?)?;
        let group = table.checked_add(usize::from(reader.u16(offset)?))?;
        let records = usize::from(reader.u16(group)?);
        let mut rows = Vec::with_capacity(records);
        for index in 0..records {
            let at = group.checked_add(4)?.checked_add(index.checked_mul(6)?)?;
            let above = reader.u16(at.checked_add(2)?)?.cast_signed();
            let below = reader.u16(at.checked_add(4)?)?.cast_signed().checked_neg()?;
            if let (Ok(above), Ok(below)) = (u16::try_from(above), u16::try_from(below)) {
                rows.push(Rows { ppem: reader.u16(at)?, above, below });
            }
        }
        Some(rows)
    }

    /// 面 `face` の表 VDMX の、縦横比が 1:1 の装置で em が `ppem` 画素の大きさの、基線から上と下の画素の数
    /// (GDI は tmAscent と tmDescent にこの値を使う。Windows 実機 guest/msgbox.golden)。
    ///
    /// # 契約
    /// - 拒む: VDMX が無いか、1:1 の組が無いか、その大きさの記録が無いか、値が負の向きなら `None`
    /// - 後: (yMax, -yMin) @test(the_device_rows_are_those_of_windows)
    #[must_use]
    pub fn device_rows(&self, face: &Face, ppem: u32) -> Option<(u16, u16)> {
        self.device_records(face)?.into_iter().find(|rows| u32::from(rows.ppem) == ppem).map(|rows| (rows.above, rows.below))
    }

    /// 正の lfHeight `height` (行の高さ) の字の em の画素の数。
    ///
    /// Windows (guest/fontcell.golden): VDMX の行の高さが `height` の大きさがあればその一番小さいもの、無ければ `height` に一番近い
    /// 低い行の高さを持つ一番大きいもの。
    ///
    /// # 契約
    /// - 拒む: `height` が正でないか [`MEASURED_CELL`] を超える、VDMX が無い、行の高さが `height` 以下の記録が無ければ `None`
    /// - 後: 上の大きさ @test(the_cell_height_picks_the_nearest_line)
    #[must_use]
    pub fn cell_ppem(&self, face: &Face, height: i32) -> Option<u32> {
        let height = u32::try_from(height).ok().filter(|height| (1..=MEASURED_CELL).contains(height))?;
        let records = self.device_records(face)?;
        let (mut nearest, mut smallest, mut largest) = (0_u32, 0_u32, 0_u32);
        for rows in &records {
            let (line, ppem) = (rows.line(), u32::from(rows.ppem));
            if line > height || line < nearest {
                continue;
            }
            if line > nearest {
                (nearest, smallest) = (line, ppem);
            }
            largest = ppem;
        }
        (largest != 0).then_some(if nearest == height { smallest } else { largest })
    }
}

#[cfg(test)]
mod tests {
    use crate::sysface::FontFile;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Verdana の行の高さの指定は、その高さを超えず、記録の中で一番高い行の大きさを選ぶこと。
        #[test]
        fn the_cell_height_picks_the_nearest_line(height in 12i32..=120) {
            let file = FontFile::parse(&sake_testkit::machine_font("verdana.ttf").unwrap()).unwrap();
            let face = &file.faces[0];
            let line = |ppem: u32| file.device_rows(face, ppem).map(|(above, below)| u32::from(above).saturating_add(u32::from(below)));
            let limit = height.cast_unsigned();
            let picked = line(file.cell_ppem(face, height).unwrap()).unwrap();
            prop_assert!(picked <= limit);
            prop_assert!((8..=255).filter_map(line).filter(|line| *line <= limit).all(|line| line <= picked));
        }
    }
}
