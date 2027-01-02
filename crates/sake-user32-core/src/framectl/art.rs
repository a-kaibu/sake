//! 一辺ごとの絵と、それを置いた画素の矩形。

/// 一辺ごとの絵。
#[derive(Debug)]
pub(super) struct Art {
    /// 正方形の左からの列。
    pub left: i32,
    /// 正方形の上からの行。
    pub top: i32,
    /// 画素の行。`#` が黒。
    pub rows: &'static [&'static str],
}

impl Art {
    /// 左上が `(x, y)` の正方形に置いたときの、黒い画素の横の列の矩形。
    pub(super) fn ink(&self, x: i32, y: i32) -> Vec<[i32; 4]> {
        let mut runs: Vec<[i32; 4]> = Vec::new();
        for (row, line) in (y.saturating_add(self.top)..).zip(self.rows) {
            for (column, pixel) in (x.saturating_add(self.left)..).zip(line.bytes()) {
                if pixel != b'#' {
                    continue;
                }
                let end = column.saturating_add(1);
                match runs.last_mut() {
                    Some([_, top, right, _]) if *top == row && *right == column => *right = end,
                    Some(_) | None => runs.push([column, row, end, row.saturating_add(1)]),
                }
            }
        }
        runs
    }
}
