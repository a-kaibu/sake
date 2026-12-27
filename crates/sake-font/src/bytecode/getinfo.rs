//! GETINFO: 命令が描き方を尋ねる答え。

use super::{Machine, Raster};

/// GETINFO の版: Windows の白黒の描画の版。
const RASTERIZER: i64 = 35;
/// GETINFO の版: Windows の ClearType の描画の版。
const CLEARTYPE_RASTERIZER: i64 = 40;
/// GETINFO の答えの、灰色の滑らかさが働くビット。
const GRAYSCALE: i64 = 1 << 12;
/// GETINFO の答えの、ClearType が働くビット。
const CLEARTYPE_ENABLED: i64 = 1 << 13;
/// GETINFO の答えの、白黒の描画の送り幅に合わせるビット。
const COMPATIBLE_WIDTHS: i64 = 1 << 14;

impl Machine<'_> {
    /// 尋ねる項目のビットを下ろし、答えを積む。
    ///
    /// # 契約
    /// - 拒む: スタックが空なら `None`
    /// - 後: 版と、横と縦の大きさの違いと、[`Raster`] の働くビット @test(the_gray_rasterizer_answers_the_grayscale_bit)
    pub(super) fn information(&mut self) -> Option<()> {
        let asked = self.pop()?;
        let stretched = if asked & 4 != 0 && self.ppem.wide != self.ppem.tall { 1 << 9 } else { 0 };
        let answer = match self.raster {
            Raster::Bilevel => if asked & 1 == 0 { 0 } else { RASTERIZER },
            Raster::Grayscale => {
                let version = if asked & 1 == 0 { 0 } else { RASTERIZER };
                let gray = if asked & 32 != 0 { GRAYSCALE } else { 0 };
                version | gray
            }
            Raster::ClearType(_) | Raster::Natural => {
                let version = if asked & 1 == 0 { 0 } else { CLEARTYPE_RASTERIZER };
                let enabled = if asked & 64 != 0 { CLEARTYPE_ENABLED } else { 0 };
                let compatible = if asked & 128 != 0 && self.raster != Raster::Natural { COMPATIBLE_WIDTHS } else { 0 };
                version | enabled | compatible
            }
        };
        self.stack.push(answer | stretched);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::Raster;
    use crate::bytecode::tests::blank;
    use crate::cleartype::Dropout;

    /// 灰色の描画は GETINFO の灰色のビットに答え、SCANTYPE 5 で先端を除いた smart な補い方を選ぶこと。
    #[test]
    fn the_gray_rasterizer_answers_the_grayscale_bit() {
        let mut machine = blank(&[], &[0xB8, 1, 0xFF, 0x85, 0xB0, 5, 0x8D]).unwrap();
        machine.raster = Raster::Grayscale;
        assert_eq!(machine.dropout(), Some(Dropout::SmartWithoutStubs));
        machine.stack.push(1 | 32 | 64);
        machine.information().unwrap();
        assert_eq!(machine.stack.pop(), Some(0x23 | 1 << 12));
    }
}
