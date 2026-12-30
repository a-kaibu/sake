//! 字の行の並びのバイト数と、行の箱。

use sake_num::{Absent, OrAbsent};

use super::{LineBox, Shade};
use crate::scaling::Rows;

impl Shade {
    /// 長さ `rows` の行の並びの、1 行のバイト数と全体のバイト数。行の長さは最初の行のもの。
    ///
    /// # 契約
    /// - 後: 1 行は [`Shade::stride`]、全体はその行の数倍 @kani(gdi_shade_need) @test(sake::guests glyphbits::the_default_host_matches_windows)
    #[must_use]
    pub fn need(self, rows: impl ExactSizeIterator<Item = usize>) -> (usize, usize) {
        let count = rows.len();
        let mut rows = rows;
        let stride = self.stride(rows.next().absent(Absent::Empty, 0));
        (stride, stride.saturating_mul(count))
    }
}

impl From<Rows> for LineBox {
    fn from(rows: Rows) -> LineBox {
        LineBox { bottom: rows.bottom(), top: i64::from(rows.ascent) }
    }
}
