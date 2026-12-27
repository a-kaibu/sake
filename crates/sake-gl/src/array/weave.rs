//! 一つにまとめた並びの形と、並びの引数。

use super::*;

/// 一つにまとめた並びの形 (glInterleavedArrays)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Weave {
    /// テクスチャの座標の成分の数。
    pub(super) coord: Option<i32>,
    /// 色の成分の数と型。
    pub(super) color: Option<(i32, Kind)>,
    /// 法線があるか。
    pub(super) normal: bool,
    /// 位置の成分の数。
    pub(super) vertex: i32,
}

impl Weave {
    /// 語 `form` の形。
    ///
    /// # 契約
    /// - 拒む: GL_V2F から GL_T4F_C4F_N3F_V4F の外の語は `None`
    /// - 後: GL 1.1 の表 2.5 の形 @test(woven_arrays_follow_their_form)
    #[flux_rs::spec(fn(u32) -> Option<Weave>)]
    pub(super) const fn new(form: u32) -> Option<Weave> {
        let (coord, color, normal, vertex) = match form {
            0x2a20 => (None, None, false, 2),
            0x2a21 => (None, None, false, 3),
            0x2a22 => (None, Some((4, Kind::UnsignedByte)), false, 2),
            0x2a23 => (None, Some((4, Kind::UnsignedByte)), false, 3),
            0x2a24 => (None, Some((3, Kind::Float)), false, 3),
            0x2a25 => (None, None, true, 3),
            0x2a26 => (None, Some((4, Kind::Float)), true, 3),
            0x2a27 => (Some(2), None, false, 3),
            0x2a28 => (Some(4), None, false, 4),
            0x2a29 => (Some(2), Some((4, Kind::UnsignedByte)), false, 3),
            0x2a2a => (Some(2), Some((3, Kind::Float)), false, 3),
            0x2a2b => (Some(2), None, true, 3),
            0x2a2c => (Some(2), Some((4, Kind::Float)), true, 3),
            0x2a2d => (Some(4), Some((4, Kind::Float)), true, 4),
            _ => return None,
        };
        Some(Weave { coord, color, normal, vertex })
    }
}

/// 並びの形の引数 (glVertexPointer など)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 一つの要素の成分の数。
    pub size: i32,
    /// 成分の型の語。
    pub kind: u32,
    /// 要素の間のバイトの数。
    pub stride: i32,
}

/// 一つにまとめた並びの引数 (glInterleavedArrays)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Woven {
    /// 形の語。
    pub form: u32,
    /// 要素の間のバイトの数。
    pub stride: i32,
}

/// 形の表の最後の語 (GL_T4F_C4F_N4F_V4F)。
pub(super) const LAST_FORM: u32 = 0x2a2d;

impl Woven {
    /// 形の語が表の後か。Windows は表の後の語を拒まず、表の後のメモリを形として読む。
    ///
    /// # 契約
    /// - 後: [`LAST_FORM`] より大きい語だけ `true` @test(forms_past_the_table_are_told_apart)
    #[must_use]
    #[flux_rs::spec(fn(Woven) -> bool)]
    pub const fn is_past_table(self) -> bool {
        self.form > LAST_FORM
    }
}
