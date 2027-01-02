//! 頂点と面の画素を読む。

use super::*;

/// 画素を測った頂点の形 (D3DFVF_XYZRHW か D3DFVF_XYZ に足したもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Vertex {
    /// 位置が行列で変換する D3DFVF_XYZ か (そうでなければ画面の位置と同次座標の逆数)。
    pub(super) moved: bool,
    /// D3DFVF_DIFFUSE の色を持つか。持たなければ白。
    diffuse: bool,
    /// D3DFVF_SPECULAR の色を持つか。
    specular: bool,
    /// テクスチャの座標の組の数。持たなければ座標は 0。
    sets: u8,
}

impl Vertex {
    /// 線と点を測った形 (D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1)。
    pub(super) const PLAIN: Self = Vertex { moved: false, diffuse: true, specular: false, sets: 1 };

    /// D3DFVF の語 `fvf` の形。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない形なら `None`
    /// - 後: 語の並びの形 @test(every_measured_form_has_its_bytes) @test(sake::guests d3d9fvf::the_default_host_matches_windows) @test(sake::guests d3d9xyz::the_default_host_matches_windows)
    pub(super) const fn from_fvf(fvf: u32) -> Option<Self> {
        let (moved, sets) = match fvf & !(0x40 | 0x80) {
            0x002 => (true, 0),
            0x102 => (true, 1),
            0x004 => (false, 0),
            0x104 => (false, 1),
            0x204 => (false, 2),
            _ => return None,
        };
        let vertex = Vertex { moved, diffuse: fvf & 0x40 != 0, specular: fvf & 0x80 != 0, sets };
        // 二組の座標と二つ目の色を持つ形と、行列で変換する二つ目の色は測っていない。
        if vertex.specular && (vertex.sets == 2 || vertex.moved) {
            return None;
        }
        Some(vertex)
    }

    /// 頂点一つのバイト数。
    #[flux_rs::spec(fn(Self) -> usize)]
    pub(super) const fn bytes(self) -> usize {
        let colors = match (self.diffuse, self.specular) {
            (true, true) => 8usize,
            (true, false) | (false, true) => 4,
            (false, false) => 0,
        };
        let coordinates = match self.sets {
            0 => 0,
            1 => 8,
            _ => 16,
        };
        let place: usize = if self.moved { 12 } else { 16 };
        place.saturating_add(colors).saturating_add(coordinates)
    }
}

/// 頂点の位置の大きさの限り。
pub(super) const FARTHEST: f32 = 16384.0;

/// 画素を測った値に決まっている描画の状態 (D3DRENDERSTATETYPE と値)。
pub(super) const FIXED: [(u32, u32); 11] = [
    (8, 3),     // FILLMODE = SOLID
    (9, 2),     // SHADEMODE = GOURAUD
    (26, 0),    // DITHERENABLE
    (28, 0),    // FOGENABLE
    (52, 0),    // STENCILENABLE
    (128, 0),   // WRAP0
    (168, 0xF), // COLORWRITEENABLE
    (171, 1),   // BLENDOP = ADD
    (174, 0),   // SCISSORTESTENABLE
    (194, 0),   // SRGBWRITEENABLE
    (206, 0),   // SEPARATEALPHABLENDENABLE
];
/// 画素を測った値に決まっている標本の取り方 (D3DSAMPLERSTATETYPE と値)。
pub(super) const FIXED_SAMPLER: [(u32, u32); 4] = [
    (7, 0),  // MIPFILTER = NONE
    (8, 0),  // MIPMAPLODBIAS
    (9, 0),  // MAXMIPLEVEL
    (11, 0), // SRGBTEXTURE
];

/// 状態 `state` の描き方。`depth` は深度の面を持つ装置か。
///
/// # 契約
/// - 拒む: 画素を測っていない組なら `None`
/// - 後: 状態の値の [`Pipeline::of`] @test(sake::guests d3d9draw::the_default_host_matches_windows)
pub(super) fn pipeline_of(state: &State, depth: bool) -> Option<Pipeline> {
    let render = |index: u32| state.word(Key::Render(index));
    let stage = |index: u32| state.word(Key::Stage(0, index));
    let sampler = |index: u32| state.word(Key::Sampler(0, index));
    // 描くのは初めの組の座標 (D3DTSS_TEXCOORDINDEX = 0)。
    let first = stage(11) == Some(0);
    let fixed = FIXED.iter().all(|(index, value)| render(*index) == Some(*value));
    let plain = FIXED_SAMPLER.iter().all(|(index, value)| sampler(*index) == Some(*value));
    // 深度の面が無ければ深度の検査は無い。
    let flat = !depth || state.word(Z_ENABLE) == Some(0);
    let last = state.word(Key::Stage(1, 1)) == Some(1);
    // 流れの割合と面の分け方は、頂点の選び方を変える。
    let even = (0..STREAMS).all(|stream| state.word(Key::Frequency(stream)) == Some(1)) && state.word(Key::Patch) == Some(0);
    // 据えたシェーダーは、段と形の代わりに色と位置を決める。
    let unshaded = state.bound(Key::VertexShader).is_none() && state.bound(Key::PixelShader).is_none();
    if !(first && fixed && plain && flat && last && even && unshaded) {
        return None;
    }
    Pipeline::of(&DrawWords {
        cull: render(22)?,
        blend: [render(27)?, render(19)?, render(20)?],
        test: [render(15)?, render(24)?, render(25)?],
        specular: render(29)? != 0,
        color: [stage(1)?, stage(2)?, stage(3)?],
        alpha: [stage(4)?, stage(5)?, stage(6)?],
        address: [sampler(1)?, sampler(2)?],
        filter: [sampler(5)?, sampler(6)?],
    })
}

/// 形 `vertex` の頂点一つのバイト列の、描く先に置いた頂点と同次座標の逆数。行列で変換する形は `camera` で置く。
///
/// # 契約
/// - 拒む: 短いか、奥行きが手前と奥の外か、同次座標の逆数が正の有限の数でないか、位置か座標が ±16384 の外か、変換する形に `camera` が無ければ `None`
/// - 後: 位置は 1/256 画素へ、半分は偶数へ丸めたもの。変換した位置は丸めた位置を持つ @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9fvf::the_default_host_matches_windows) @test(sake::guests d3d9xyz::the_default_host_matches_windows)
pub(super) fn corner(bytes: &[u8], vertex: Vertex, camera: Option<&Camera>) -> Option<(Corner, f32)> {
    let mut words = bytes.as_chunks::<4>().0.iter().copied().map(f32::from_le_bytes);
    let (place, rhw) = if vertex.moved {
        let placed = camera?.place([words.next()?, words.next()?, words.next()?])?;
        (placed.screen, placed.rhw)
    } else {
        let [x, y, z, rhw] = [words.next()?, words.next()?, words.next()?, words.next()?];
        if !(0.0..=1.0).contains(&z) {
            return None;
        }
        ([x, y], rhw)
    };
    let mut words = words.map(f32::to_le_bytes);
    let color = if vertex.diffuse { words.next()? } else { [u8::MAX; 4] };
    let glow = if vertex.specular { words.next()? } else { [0; 4] };
    // 描くのは初めの組の座標。
    let uv = if vertex.sets == 0 { [0.0; 2] } else { [words.next()?, words.next()?].map(f32::from_le_bytes) };
    let near = |at: f32| at.abs() <= FARTHEST;
    let [x, y] = place;
    if !(rhw > 0.0 && rhw.is_finite() && near(x) && near(y) && uv.iter().copied().all(near)) {
        return None;
    }
    let snap = |at: f32| trunc_i32((at * 256.0).round_ties_even());
    let (across, down) = (snap(x), snap(y));
    // 変換した頂点の補間は、1/256 画素の位置に置いた頂点と同じ画素になる (guest/d3d9xyz.golden)。
    let place = if vertex.moved { [across, down].map(|at| sake_raster::single::narrow(f64::from(at)) / 256.0) } else { place };
    Some((Corner { x: across.into(), y: down.into(), place, color, glow, uv }, rhw))
}

/// 状態 `state` の行列と視野 `viewport` の変換。
///
/// # 契約
/// - 拒む: 光か頂点の混ぜか切り取りの面か座標の変換があるか、切り取りが無効か、行列が十六語でなければ `None`
/// - 後: 状態の行列の変換 @test(sake::guests d3d9xyz::the_default_host_matches_windows) @test(unmeasured_transforms_are_refused)
pub(super) fn camera(state: &State, target: Shape) -> Option<Camera> {
    let render = |index: u32| state.word(Key::Render(index));
    // LIGHTING・VERTEXBLEND・CLIPPLANEENABLE は 0、CLIPPING は 1、TEXTURETRANSFORMFLAGS は 0。
    let plain = [(137, 0), (151, 0), (152, 0), (136, 1)].iter().all(|(index, value)| render(*index) == Some(*value));
    if !(plain && state.word(Key::Stage(0, 24)) == Some(0)) {
        return None;
    }
    let matrix = |index: u32| state.words::<16>(Key::Transform(index)).map(|words| words.map(f32::from_bits));
    let view = Viewport::of(state)?;
    // 描く先の全体の視野だけを測った。
    let [left, top, width, height, near, far] = view.words();
    if [left, top, width, height] != [0, 0, target.width, target.height] {
        return None;
    }
    let size = View { x: 0, y: 0, width: u16::try_from(width).ok()?, height: u16::try_from(height).ok()?, near: f32::from_bits(near), far: f32::from_bits(far) };
    Some(Camera::new([matrix(256)?, matrix(2)?, matrix(3)?], size))
}

/// 形 `shape` で画素 `pixels` のテクスチャの標本の元。
///
/// # 契約
/// - 拒む: 大きさが 16 ビットに収まらないか、点の標本で大きさが 2 の冪でなければ `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d9draw::the_default_host_matches_windows)
pub(super) fn sampled(shape: Shape, texels: Rc<Vec<u8>>, pipeline: Pipeline) -> Option<Sheet> {
    if pipeline.filter == Filter::Point && !(shape.width.is_power_of_two() && shape.height.is_power_of_two()) {
        return None;
    }
    Some(Sheet {
        width: u16::try_from(shape.width).ok()?,
        height: u16::try_from(shape.height).ok()?,
        texels,
        alpha: shape.has_alpha(),
        address: pipeline.address,
        filter: pipeline.filter,
        mixing: shape.mixing(),
    })
}
