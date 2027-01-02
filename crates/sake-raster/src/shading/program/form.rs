//! 資源の口の宣言した次元。

use sake_save::Save;

/// 資源の口の宣言した次元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Form {
    /// 1D の一枚。
    Line,
    /// 1D の枚の並び。
    Lines,
    /// 2D の一枚。
    Plane,
    /// 2D の枚の並び。
    Planes,
    /// 3D。
    Volume,
    /// 立方体。
    Cube,
}

impl Form {
    /// 1D のテクスチャかその枚の並びか。
    ///
    /// # 契約
    /// - 後: [`Form::Line`] と [`Form::Lines`] だけが真 @test(a_line_keeps_only_its_column_and_slice)
    #[must_use]
    pub const fn is_line(self) -> bool {
        match self {
            Form::Line | Form::Lines => true,
            Form::Plane | Form::Planes | Form::Volume | Form::Cube => false,
        }
    }
}

