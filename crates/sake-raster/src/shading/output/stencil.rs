//! 深度とステンシルの判定。

use super::*;

/// 比べ方 (D3D11_COMPARISON_FUNC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Compare {
    /// 常に偽。
    #[save(1)]
    Never,
    /// 小さい。
    #[save(2)]
    Less,
    /// 等しい。
    #[save(3)]
    Equal,
    /// 大きくない。
    #[save(4)]
    AtMost,
    /// 大きい。
    #[save(5)]
    Greater,
    /// 等しくない。
    #[save(6)]
    Unequal,
    /// 小さくない。
    #[save(7)]
    AtLeast,
    /// 常に真。
    #[save(8)]
    Always,
}

impl Compare {
    /// 番号 `word` の比べ方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: D3D11_COMPARISON_FUNC の番号の比べ方 @kani(shading_compares)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Compare::Never,
            2 => Compare::Less,
            3 => Compare::Equal,
            4 => Compare::AtMost,
            5 => Compare::Greater,
            6 => Compare::Unequal,
            7 => Compare::AtLeast,
            8 => Compare::Always,
            _ => return None,
        })
    }

    /// 新しい値 `new` を、在る値 `old` と比べる。
    ///
    /// # 契約
    /// - 後: 比べ方の真偽。NaN は「常に真」と「等しくない」だけが真 @kani(shading_compares)
    pub(in crate::shading) fn holds<T: PartialOrd>(self, new: T, old: T) -> bool {
        match self {
            Compare::Never => false,
            Compare::Less => new < old,
            Compare::Equal => new == old,
            Compare::AtMost => new <= old,
            Compare::Greater => new > old,
            Compare::Unequal => new != old,
            Compare::AtLeast => new >= old,
            Compare::Always => true,
        }
    }
}

/// ステンシルの書き方 (D3D11_STENCIL_OP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Keep {
    /// そのまま。
    #[save(1)]
    Stay,
    /// 0。
    #[save(2)]
    Zero,
    /// 基準の値。
    #[save(3)]
    Replace,
    /// 1 を足し、255 で止める。
    #[save(4)]
    Raise,
    /// 1 を引き、0 で止める。
    #[save(5)]
    Lower,
    /// 全てのビットの逆。
    #[save(6)]
    Invert,
    /// 1 を足し、255 の次は 0。
    #[save(7)]
    Next,
    /// 1 を引き、0 の前は 255。
    #[save(8)]
    Before,
}

impl Keep {
    /// 番号 `word` の書き方。
    ///
    /// # 契約
    /// - 拒む: 1 から 8 でなければ `None`
    /// - 後: D3D11_STENCIL_OP の番号の書き方 @kani(shading_stencils)
    #[must_use]
    pub const fn of(word: u32) -> Option<Self> {
        Some(match word {
            1 => Keep::Stay,
            2 => Keep::Zero,
            3 => Keep::Replace,
            4 => Keep::Raise,
            5 => Keep::Lower,
            6 => Keep::Invert,
            7 => Keep::Next,
            8 => Keep::Before,
            _ => return None,
        })
    }

    /// 在る値 `old` と基準 `reference` の、新しい値。
    ///
    /// # 契約
    /// - 後: 書き方の値 @kani(shading_stencils)
    pub(in crate::shading) const fn apply(self, old: u8, reference: u8) -> u8 {
        match self {
            Keep::Stay => old,
            Keep::Zero => 0,
            Keep::Replace => reference,
            Keep::Raise => old.saturating_add(1),
            Keep::Lower => old.saturating_sub(1),
            Keep::Invert => !old,
            Keep::Next => old.wrapping_add(1),
            Keep::Before => old.wrapping_sub(1),
        }
    }
}

/// 三角形の一つの向きの、ステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Side {
    /// 試しに落ちたとき。
    #[save(1)]
    pub fail: Keep,
    /// 深さの試しに落ちたとき。
    #[save(2)]
    pub behind: Keep,
    /// 両方通ったとき。
    #[save(3)]
    pub pass: Keep,
    /// 比べ方。
    #[save(4)]
    pub compare: Compare,
}

/// ステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stencil {
    /// 読むビットと書くビット。
    #[save(1)]
    pub masks: [u8; 2],
    /// 基準の値。
    #[save(2)]
    pub reference: u8,
    /// 表と裏。
    #[save(3)]
    pub sides: [Side; 2],
}

/// 深さとステンシルの試し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Test {
    /// 深さの比べ方と、書くか。試さなければ `None`。
    #[save(1)]
    pub depth: Option<(Compare, bool)>,
    /// ステンシル。試さなければ `None`。
    #[save(2)]
    pub stencil: Option<Stencil>,
    /// 試す面の並び。
    #[save(3, absent = Depths::Single)]
    pub depths: Depths,
}

/// 深さの面の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Depths {
    /// 単精度の深さと、8 ビットのステンシル (D32_FLOAT_S8X24_UINT)。
    #[save(1)]
    Single,
    /// 0 から 1 の 16 ビットの深さだけ (D16_UNORM)。
    #[save(2)]
    Short,
}

impl Depths {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 並びの一画素の大きさ @test(short_depths_are_rounded_before_the_test)
    pub(in crate::shading) const fn size(self) -> usize {
        match self {
            Depths::Single => 8,
            Depths::Short => 2,
        }
    }
}

impl Test {
    /// どの画素も描いてよいか。
    ///
    /// # 契約
    /// - 後: 深さもステンシルも常に通るなら真 @test(blend_words_are_the_measured_ones)
    #[must_use]
    pub(in crate::shading) fn always(&self) -> bool {
        self.depth.is_none_or(|(compare, _)| compare == Compare::Always) && self.stencil.is_none_or(|stencil| stencil.sides.iter().all(|side| side.compare == Compare::Always))
    }

    /// 深さ `depth` の、表なら `front` の画素を、在る画素 `line` と試して書く。
    ///
    /// # 契約
    /// - 後: 描いてよければ真。画素は D3D11 の決まりの通りの深さとステンシルになる。16 ビットの深さは丸めてから比べ、ステンシルは無い @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11half::the_default_host_matches_windows)
    pub(in crate::shading) fn draw(&self, depth: f32, front: bool, line: &mut [u8]) -> bool {
        match self.depths {
            Depths::Single => line.first_chunk_mut().is_some_and(|pixel| self.single(depth, front, pixel)),
            Depths::Short => line.first_chunk_mut().is_some_and(|pixel| self.short(depth, pixel)),
        }
    }

    /// 16 ビットの深さの画素を試して書く。
    ///
    /// # 契約
    /// - 後: 描いてよければ真。丸めた深さで比べ、描いて書くなら丸めた深さになる @test(short_depths_are_rounded_before_the_test) @test(sake::guests d3d11half::the_default_host_matches_windows)
    pub(super) fn short(&self, depth: f32, pixel: &mut [u8; 2]) -> bool {
        let [low, high, ..] = unorm(depth.to_bits(), 0xFFFF, Tie::Even).to_le_bytes();
        let (new, old) = (u16::from_le_bytes([low, high]), u16::from_le_bytes(*pixel));
        let drawn = self.depth.is_none_or(|(compare, _)| compare.holds(new, old));
        if drawn && self.depth.is_some_and(|(_, writes)| writes) {
            *pixel = [low, high];
        }
        drawn
    }

    /// 単精度の深さとステンシルの画素を試して書く。
    ///
    /// # 契約
    /// - 後: 描いてよければ真。画素は D3D11 の決まりの通りの深さとステンシルになる @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn single(&self, depth: f32, front: bool, pixel: &mut [u8; 8]) -> bool {
        let [a, b, c, d, stencil, e, f, g] = *pixel;
        let old = f32::from_le_bytes([a, b, c, d]);
        let near = self.depth.is_none_or(|(compare, _)| compare.holds(depth, old));
        let (seen, made) = match &self.stencil {
            None => (true, stencil),
            Some(Stencil { masks: [read, write], reference, sides: [one, other] }) => {
                let side = if front { one } else { other };
                let seen = side.compare.holds(reference & read, stencil & read);
                let act = match (seen, near) {
                    (false, _) => side.fail,
                    (true, false) => side.behind,
                    (true, true) => side.pass,
                };
                (seen, (act.apply(stencil, *reference) & write) | (stencil & !write))
            }
        };
        let drawn = seen && near;
        let kept = if drawn && self.depth.is_some_and(|(_, writes)| writes) { depth } else { old };
        let [a, b, c, d] = kept.to_le_bytes();
        *pixel = [a, b, c, d, made, e, f, g];
        drawn
    }
}
