//! 成分の値の丸め、ディザ、フィルタの旗。

use super::*;

/// 段を切り捨てる前の計算の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 倍精度。
    Double,
    /// 単精度。ちょうど半分に縮める BOX の丸め方 (guest/d3dxtexfile.golden の 565 の段)。8 ビットより広い成分は倍精度
    /// (guest/d3dxtexwide.golden の "rgb mips")。
    Single,
}

/// 語の成分の値 (0 から 1)。成分が無ければ `None`。
pub(super) fn part(word: u64, at: Field) -> Option<f32> {
    let top = largest(at.width)?;
    let [b0, b1, b2, b3, ..] = (word >> at.shift).to_le_bytes();
    let value = u32::from_le_bytes([b0, b1, b2, b3]) & top;
    Some(real(value) * (1.0 / real(top)))
}

/// `width` 桁の最大の値。0 桁は `None`。
pub(super) fn largest(width: u32) -> Option<u32> {
    (width != 0).then(|| (1u32 << width.min(31)).saturating_sub(1))
}

pub(super) fn real(value: u32) -> f32 {
    nearest_f32(i64::from(value))
}

/// `floor(value * 最大 + bias)` を 0 と最大の間に止めた値。
pub(super) fn quantized(value: f32, width: u32, bias: f32, precision: Precision) -> u32 {
    let top = largest(width).absent(Absent::OutOfRange, 0);
    let scaled = floor_i32(match precision {
        Precision::Single if width <= 8 => f64::from(value * real(top) + bias),
        Precision::Single | Precision::Double => f64::from(value) * f64::from(top) + f64::from(bias),
    });
    scaled.max(0).unsigned_abs().min(top)
}

/// ディザの有無で、幅 `width` の書く矩形の `at` の画素の切り捨ての前に足す値。
/// 奇数の行は、並びの横の位置が幅を四で割った余りだけ左にずれる。立体の面は、偶数の行は面の番号だけ右に、奇数の行は左にずれる。
///
/// # 契約
/// - 後: ディザ無しは 1/2、有りは (並びの値 + 1/2) / 16 @test(dithering_keeps_exact_values)
#[must_use]
pub fn bias(dither: bool, At { x, y, z }: At, width: u32) -> f32 {
    if !dither {
        return 0.5;
    }
    let index = |at: u32| usize::from(at.to_le_bytes()[0] % 4);
    let column = if y % 2 == 0 { x.wrapping_add(z) } else { x.wrapping_sub(width).wrapping_sub(z) };
    let rank = DITHER.get(index(y)).and_then(|row| row.get(index(column))).copied().absent(Absent::PastEnd, 0);
    (f32::from(rank) + 0.5) / 16.0
}

/// 大きさの変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// D3DX_FILTER_NONE: 左上から写し、足りない所は透明な黒。
    None,
    /// D3DX_FILTER_POINT。
    Point,
    /// D3DX_FILTER_LINEAR。
    Linear,
    /// D3DX_FILTER_TRIANGLE。
    Triangle,
    /// D3DX_FILTER_BOX: どの軸もちょうど半分 (か 1 から 1) なら 2x2 の平均、そうでなければ三角。
    Box,
}

/// フィルタの旗の意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// 大きさの変え方。
    pub kind: Kind,
    /// 左右の端を折り返す (D3DX_FILTER_MIRROR_U)。折り返さなければ反対の端につながる。
    pub mirror_u: bool,
    /// 上下の端を折り返す (D3DX_FILTER_MIRROR_V)。
    pub mirror_v: bool,
    /// 奥行きの端を折り返す (D3DX_FILTER_MIRROR_W)。
    pub mirror_w: bool,
    /// ディザ (D3DX_FILTER_DITHER)。
    pub dither: bool,
}

/// フィルタの旗を読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 変え方の番号が 1 から 5 の外か、知らない旗: D3DERR_INVALIDCALL。
    Invalid,
    /// 直し方を実機で測っていない旗 (誤差拡散と sRGB)。
    Unmeasured,
}

/// D3DX_DEFAULT: TRIANGLE | DITHER。
pub(super) const DEFAULT: u32 = u32::MAX;

impl Filter {
    /// 立体を `from` から `to` にするときに、和を取る順の丸めを実機で決められていないか。
    ///
    /// # 契約
    /// - 後: 大きさが変わり、ディザが無く、POINT と NONE と、ちょうど半分の BOX でないとき @test(dithered_and_point_solids_are_pinned) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    #[must_use]
    pub fn unpinned(self, from: Cells, to: Cells) -> bool {
        let boxed = self.kind == Kind::Box && halved_solid(from, to);
        from != to && !self.dither && !boxed && matches!(self.kind, Kind::Linear | Kind::Triangle | Kind::Box)
    }

    /// 立方体の面を `from` から `to` にするときに、和を取る順の丸めを実機で決められていないか。
    ///
    /// # 契約
    /// - 後: ディザの無い TRIANGLE か半分でない BOX で、どちらかの辺が縮むとき @test(a_shrunk_cube_face_is_unpinned) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    #[must_use]
    pub fn unpinned_on_face(self, from: Size<u32>, to: Size<u32>) -> bool {
        let halved = from.width == to.width.saturating_mul(2) && from.height == to.height.saturating_mul(2);
        let shrunk = to.width < from.width || to.height < from.height;
        shrunk && !self.dither && (self.kind == Kind::Triangle || self.kind == Kind::Box && !halved)
    }

    /// 立方体の面を画像から読むときのフィルタ: 面の端はつながず折り返す。
    ///
    /// # 契約
    /// - 後: 左右も上下も折り返す @test(a_cube_face_mirrors_its_edges) @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
    #[must_use]
    pub const fn on_cube_face(self) -> Filter {
        Filter { mirror_u: true, mirror_v: true, ..self }
    }

    /// 旗の値を読む。
    ///
    /// # 契約
    /// - 拒む: 上の [`Refused`]
    /// - 後: D3DX_DEFAULT は TRIANGLE | DITHER @test(the_default_filter_is_a_dithered_triangle)
    pub const fn read(flags: u32) -> Result<Filter, Refused> {
        let flags = if flags == DEFAULT { 4 | 0x8_0000 } else { flags };
        let kind = match flags & 0xFFFF {
            1 => Kind::None,
            2 => Kind::Point,
            3 => Kind::Linear,
            4 => Kind::Triangle,
            5 => Kind::Box,
            _ => return Err(Refused::Invalid),
        };
        if flags & 0x70_0000 != 0 {
            return Err(Refused::Unmeasured);
        }
        if flags & !0x7F_FFFF != 0 {
            return Err(Refused::Invalid);
        }
        Ok(Filter { kind, mirror_u: flags & 0x1_0000 != 0, mirror_v: flags & 0x2_0000 != 0, mirror_w: flags & 0x4_0000 != 0, dither: flags & 0x8_0000 != 0 })
    }
}
