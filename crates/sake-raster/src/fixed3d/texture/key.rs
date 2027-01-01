//! Direct3D 7 の HAL の装置のカラーキー: 重みのあるテクセルがどれもキーの色の画素は描かない (guest/d3d7halkey.golden)。

use super::super::texture::{Filter, STEPS, Texture, step};

use crate::single::floor_i32;

impl Texture<'_> {
    /// 座標 `at` (1 が幅と高さ) の画素が透けるか。
    ///
    /// # 契約
    /// - 後: 点の標本ならそのテクセルが、ほかは重みのある四つのテクセルが全てキーの色なら真。縁の色はキーに合わない @test(sake::guests d3d7halkey::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn hides(&self, [u, v]: [f64; 2]) -> bool {
        let Some(key) = self.key else { return false };
        let level = &self.level;
        let keyed = |column: i32, row: i32| self.raw(level, column, row).is_some_and(|(raw, _)| raw.iter().rev().fold(0u32, |value, byte| value.wrapping_shl(8) | u32::from(*byte)) & key.mask == key.value);
        let (across, down) = (u * f64::from(level.width), v * f64::from(level.height));
        if self.filter == Filter::Point {
            let snapped = |at: f64| floor_i32((at * 64.0).round() / 64.0);
            return keyed(snapped(across), snapped(down));
        }
        let ((left, far), (top, below)) = (step(across, self.subtexel), step(down, self.subtexel));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        let (near, above) = (STEPS.saturating_sub(far), STEPS.saturating_sub(below));
        let parts = [(left, top, [near, above]), (right, top, [far, above]), (left, bottom, [near, below]), (right, bottom, [far, below])];
        for (column, row, weights) in parts {
            if !weights.contains(&0) && !keyed(column, row) {
                return false;
            }
        }
        true
    }
}
