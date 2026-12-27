//! 面の一つの画素の値の読み書き。

use super::*;

impl Frame {
    /// 色の面 `plane` の画素 `at` の、色の番号。
    ///
    /// # 契約
    /// - 後: 画素の値の番号。面の外は 0 @test(rows_go_in_and_out)
    pub(super) fn index_at(&self, plane: Plane, at: usize) -> u32 {
        self.pixels(plane).get(at).map(|raw| self.cells.decode(*raw)).absent(Absent::PastEnd, 0)
    }

    /// 色の面 `plane` の画素 `at` の、色の番号のビット `mask` だけを `value` にする。
    ///
    /// # 契約
    /// - 後: `mask` のビットだけを替えた番号の画素の値になる @test(rows_go_in_and_out)
    #[flux_rs::spec(fn(&mut Self, Plane, usize, u32, u32))]
    pub(super) fn write_index_at(&mut self, plane: Plane, at: usize, value: u32, mask: u32) {
        let raw = self.cells.encode(self.index_at(plane, at) & !mask | value & mask);
        if let Some(held) = self.pixels_mut(plane).get_mut(at) {
            *held = raw;
        }
    }

    /// 色の面 `plane` の画素 `at` を、端数のある番号をディザで消した番号 `value` にする (glClear)。
    ///
    /// # 契約
    /// - 後: [`Cells::uneven`] の画素の値になる @test(uneven_indexes_are_dithered)
    #[flux_rs::spec(fn(&mut Self, Plane, usize, u32))]
    pub(super) fn write_uneven_at(&mut self, plane: Plane, at: usize, value: u32) {
        let raw = self.cells.uneven(value);
        if let Some(held) = self.pixels_mut(plane).get_mut(at) {
            *held = raw;
        }
    }

    /// 画素 `at` のアルファ。
    ///
    /// # 契約
    /// - 拒む: アルファの無い形式は `None`
    /// - 後: 覚えている値 @test(rows_go_in_and_out)
    pub(super) fn alpha_at(&self, at: usize) -> Option<u8> {
        self.alpha.get(at).copied()
    }

    /// 画素 `at` の奥行き。
    ///
    /// # 契約
    /// - 後: 覚えている固定小数点 @test(depths_become_fixed_points)
    pub(crate) fn depth_at(&self, at: usize) -> u64 {
        self.depth.get(at).copied().absent(Absent::PastEnd, 0)
    }

    /// 画素 `at` のステンシルの値。
    ///
    /// # 契約
    /// - 後: 覚えている値 @test(stencil_operations_stay_in_the_written_bits)
    pub(super) fn stencil_at(&self, at: usize) -> u8 {
        self.stencil.get(at).copied().absent(Absent::PastEnd, 0)
    }

    /// 画素 `at` のステンシルの値の、書いてよいビット `mask` だけを `value` にする。
    ///
    /// # 契約
    /// - 後: `mask` のビットだけが変わる @test(stencil_operations_stay_in_the_written_bits)
    #[flux_rs::spec(fn(&mut Self, usize, u8, u8))]
    pub(super) fn write_stencil(&mut self, at: usize, value: u8, mask: u8) {
        if let Some(held) = self.stencil.get_mut(at) {
            *held = *held & !mask | value & mask;
        }
    }

    /// 画素 `at` のステンシルの値に演算 `operation` を行う。
    ///
    /// # 契約
    /// - 後: 書いてよいビットだけが演算の値になる。増やす演算と減らす演算は端で止まる @test(stencil_operations_stay_in_the_written_bits)
    #[flux_rs::spec(fn(&mut Self, usize, StencilOp, StencilBuffer))]
    pub(super) fn step_stencil(&mut self, at: usize, operation: StencilOp, state: StencilBuffer) {
        let held = self.stencil_at(at);
        let value = match operation {
            StencilOp::Keep => held,
            StencilOp::Zero => 0,
            StencilOp::Replace => state.reference,
            StencilOp::Incr => held.saturating_add(1),
            StencilOp::Decr => held.saturating_sub(1),
            StencilOp::Invert => !held,
        };
        self.write_stencil(at, value, state.write);
    }
}
