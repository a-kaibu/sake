//! Direct3D 7 の HAL の装置の DrawPrimitive の状態を、共通の描画 ([`sake_raster::fixed3d`]) の手順に直す。
//!
//! 実機 (guest/d3d7haltri.golden・d3d7halcopy.golden、CI の Windows Server 2025): 画面座標の頂点の三角形・線・点の画素は、
//! Direct3D 8 の装置と同じ規則で決まる。測っていない状態のある描画は `None` で止める。

pub mod early;
pub mod space;

use sake_num::{Absent, OrAbsent as _};
use crate::depth::{HalDepth, stencil_of};
use sake_raster::fixed3d::{Address, AlphaTest, Blend, BlendCodes, Body, Compare, CoordinateCodes, Coordinates, Cull, Depth, Fill, Filter, FilterCodes, Fog, FogMode, Format, Generation, Key, Level, Output, Pipeline, PointRule, Shape, Space, Stage, Texture, View};

use crate::devices::Rasterizer;
use crate::states::state_default;
use crate::texels::texstate_default;

/// 値を測ったレンダーステートと、測った値。一覧に無いステートは既定でなければ描かない。
const fn state_is_measured(index: usize, value: u32) -> bool {
    match index {
        4 | 7 | 14 | 15 | 26..=29 | 41 | 52 => value <= 1,
        8 => matches!(value, 2 | 3),
        9 => matches!(value, 1 | 2),
        19 | 20 => matches!(value, 1..=11),
        22 => matches!(value, 1..=3),
        23 | 25 | 53..=56 => matches!(value, 1..=8),
        24 | 57 => value <= 0xff,
        34 | 36..=38 | 58..=60 | 139 => true,
        35 | 140 => value <= 3,
        48 | 137 | 141..=143 => value <= 1,
        145..=148 => value <= 2,
        _ => false,
    }
}

/// 値を測った、段 0 のテクスチャの段の状態。
const fn stage_is_measured(index: u32, value: u32) -> bool {
    match index {
        1 | 4 => matches!(value, 1..=13),
        2 => matches!(value, 0 | 2 | 3),
        3 => matches!(value, 0..=3),
        5 => matches!(value, 0 | 2),
        6 => matches!(value, 0..=2),
        12..=14 => matches!(value, 1..=4),
        18 => matches!(value, 1..=3),
        15 => true,
        16 | 17 => matches!(value, 1 | 2),
        _ => false,
    }
}

/// 測った形の頂点 (XYZRHW と色か uv、または XYZ と法線・色・uv)。
///
/// # 契約
/// - 後: 測った形なら真 @test(sake_ddraw_core::hal::tests::only_the_measured_vertex_formats)
#[must_use]
pub const fn is_measured_format(fvf: u32) -> bool {
    matches!(fvf, 0x12 | 0x42 | 0x44 | 0xd2 | 0x104 | 0x142 | 0x1c4)
}

/// 描く形 `shape` に、頂点 (索引で描くときは索引) `count` 個が余りなく組めるか。
///
/// # 契約
/// - 後: 形が一つ以上できて余りが無ければ真 @test(sake_ddraw_core::hal::tests::whole_shapes_leave_nothing)
#[must_use]
pub const fn is_whole(shape: Shape, count: u32) -> bool {
    match shape {
        Shape::Points => count >= 1,
        Shape::Lines => count >= 2 && count.is_multiple_of(2),
        Shape::LineStrip => count >= 2,
        Shape::Triangles => count >= 3 && count.is_multiple_of(3),
        Shape::Strip | Shape::Fan => count >= 3,
    }
}

/// 面の画素の形式の、測ったテクスチャの形式 (D3DFORMAT)。
///
/// # 契約
/// - 拒む: DXT1 から DXT5 のほかの FourCC か、測っていない種類かマスクなら `None`
/// - 後: DXT1 から DXT5、ARGB8888・XRGB8888・565・X1555・A1555・A4444・L8・A8L8・A8 の番号 @test(sake_ddraw_core::hal::tests::only_the_measured_masks_have_a_format)
#[must_use]
pub const fn texture_format(picture: PixelMasks) -> Option<Format> {
    const DDPF_ALPHAPIXELS: u32 = 1;
    const DDPF_FOURCC: u32 = 4;
    const DDPF_ALPHA: u32 = 2;
    const DDPF_RGB: u32 = 0x40;
    const DDPF_LUMINANCE: u32 = 0x2_0000;
    let PixelMasks { flags, four_cc, bits, masks: [red, green, blue, alpha] } = picture;
    if flags & DDPF_FOURCC != 0 {
        return if matches!(&four_cc.to_le_bytes(), b"DXT1" | b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5") { Format::of(four_cc) } else { None };
    }
    // 実機: 明るさの形式は色が明るさ、アルファだけの形式は色が 0 (d3d7halfmt.golden)。
    if flags == DDPF_ALPHA {
        return if bits == 8 { Format::of(28) } else { None };
    }
    let alpha = if flags & DDPF_ALPHAPIXELS == 0 { 0 } else { alpha };
    if flags & DDPF_LUMINANCE != 0 {
        return Format::of(match (bits, red, alpha) {
            (8, 0xff, 0) => 50,
            (16, 0xff, 0xff00) => 51,
            _ => return None,
        });
    }
    if flags & DDPF_RGB == 0 {
        return None;
    }
    Format::of(match (bits, red, green, blue, alpha) {
        (32, 0x00ff_0000, 0xff00, 0xff, 0xff00_0000) => 21,
        (32, 0x00ff_0000, 0xff00, 0xff, 0) => 22,
        (16, 0xf800, 0x07e0, 0x1f, 0) => 23,
        (16, 0x7c00, 0x03e0, 0x1f, 0) => 24,
        (16, 0x7c00, 0x03e0, 0x1f, 0x8000) => 25,
        (16, 0x0f00, 0x00f0, 0x0f, 0xf000) => 26,
        _ => return None,
    })
}

/// 形式 `picture` の面のカラーキー `low` が透けさせる画素。
///
/// 実機: α の無い形式は色のビットだけを比べ、α のある形式は α も 0 のキーに一致する画素だけが透ける (d3d7halkey.golden)。
///
/// # 契約
/// - 拒む: 565・X1555・A1555・XRGB8888・ARGB8888 のほかか、α のある形式でキーの α が 0 でなければ `None`
/// - 後: 色のマスクの中のキーと、色と α のマスク @test(sake_ddraw_core::hal::tests::a_key_names_only_measured_pixels)
#[must_use]
pub const fn color_key(picture: PixelMasks, low: u32) -> Option<Key> {
    const DDPF_ALPHAPIXELS: u32 = 1;
    const DDPF_RGB: u32 = 0x40;
    let PixelMasks { flags, four_cc: _, bits, masks: [red, green, blue, alpha] } = picture;
    if flags & !DDPF_ALPHAPIXELS != DDPF_RGB {
        return None;
    }
    let alpha = if flags & DDPF_ALPHAPIXELS == 0 { 0 } else { alpha };
    let measured = matches!((bits, red, green, blue, alpha), (16, 0xf800, 0x07e0, 0x1f, 0) | (16, 0x7c00, 0x03e0, 0x1f, 0 | 0x8000) | (32, 0x00ff_0000, 0xff00, 0xff, 0 | 0xff00_0000));
    if !measured || (flags & DDPF_ALPHAPIXELS != 0 && alpha == 0) || low & alpha != 0 {
        return None;
    }
    Some(Key { value: low & (red | green | blue), mask: red | green | blue | alpha })
}

/// 画素の形式 (DDPIXELFORMAT) の旗・ビット数・マスク (赤・緑・青・α)。
#[derive(Clone, Copy, Debug)]
pub struct PixelMasks {
    /// dwFlags。
    pub flags: u32,
    /// dwFourCC。
    pub four_cc: u32,
    /// dwRGBBitCount。
    pub bits: u32,
    /// 赤・緑・青・α のマスク。
    pub masks: [u32; 4],
}

/// 描画の時の装置の状態。
#[derive(Debug)]
pub struct Scene<'a> {
    /// レンダーステート (番号の順)。
    pub states: &'a [u32],
    /// 書いた段の状態 (段, ステート, 値)。
    pub stages: &'a [(u32, u32, u32)],
    /// ビューポート (x・y・幅・高さ・minz・maxz のビット)。
    pub viewport: [u32; 6],
    /// 深度の面の形。
    pub depth: Option<HalDepth>,
    /// 段 0 のテクスチャ。
    pub texture: Option<Picture<'a>>,
}

/// 段 0 に据えたテクスチャの画素。
#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
    /// 一行のバイト数。
    pub pitch: usize,
    /// 上の行からの画素。
    pub texels: &'a [u8],
    /// 画素の形式。
    pub format: Format,
    /// 透けさせる画素。COLORKEYENABLE (41) が切れていれば使わない。
    pub key: Option<Key>,
}

impl Scene<'_> {
    fn state(&self, index: usize) -> u32 {
        self.states.get(index).copied().absent(Absent::PastEnd, 0)
    }

    /// 段 0 の状態 `index` (書いたもの、無ければ既定)。
    ///
    /// # 契約
    /// - 後: 書いた値か既定 @test(sake_ddraw_core::hal::tests::unmeasured_states_are_not_drawn)
    #[must_use]
    pub fn word(&self, index: u32) -> u32 {
        self.stages.iter().find(|(stage, at, _)| *stage == 0 && *at == index).map(|(_, _, value)| *value).absent_with(Absent::Unset, || texstate_default(crate::texels::Stage { stage: 0, state: index }))
    }

    /// 状態が全て測った値か。
    ///
    /// # 契約
    /// - 後: 既定でないレンダーステートと段の状態が、どれも測った値なら真 @test(sake_ddraw_core::hal::tests::unmeasured_states_are_not_drawn)
    #[must_use]
    pub fn is_measured(&self) -> bool {
        let renders = (0..).zip(self.states).all(|(index, value)| state_default(Rasterizer::Hal, index) == Some(*value) || state_is_measured(index, *value) || *value == 0 && state_default(Rasterizer::Hal, index).is_none());
        let stages = self.stages.iter().all(|(stage, index, value)| *value == texstate_default(crate::texels::Stage { stage: *stage, state: *index }) || *stage == 0 && stage_is_measured(*index, *value));
        renders && stages && !self.blends_bare_texels()
    }

    /// テクスチャの色をそのまま、直線の補間で読んで、混ぜて描くか。実機はこの組だけ丸めが違う (guest/d3d6hal.c)。
    fn blends_bare_texels(&self) -> bool {
        const SELECTARG1: u32 = 2;
        const SELECTARG2: u32 = 3;
        const TEXTURE: u32 = 2;
        const LINEAR: u32 = 2;
        let bare = self.word(1) == SELECTARG1 && self.word(2) == TEXTURE || self.word(1) == SELECTARG2 && self.word(3) == TEXTURE;
        self.state(27) != 0 && self.texture.is_some() && bare && (self.word(16) == LINEAR || self.word(17) == LINEAR)
    }
}

/// 状態 `scene` の描画の手順。
///
/// # 契約
/// - 拒む: 測っていない状態か、16 ビットに収まらないビューポートなら `None`
/// - 後: 状態の手順 @test(sake::guests d3d7haltri::the_default_host_matches_windows) @test(sake::guests d3d7halcopy::the_default_host_matches_windows) @test(sake_ddraw_core::hal::tests::unmeasured_states_are_not_drawn)
#[must_use]
pub fn pipeline<'a>(scene: &Scene<'a>) -> Option<Pipeline<'a>> {
    if !scene.is_measured() {
        return None;
    }
    let on = |index: usize| scene.state(index) != 0;
    let low = |index: usize| {
        let [low, ..] = scene.state(index).to_le_bytes();
        low
    };
    let [x, y, width, height, near, far] = scene.viewport;
    let range = [f32::from_bits(near), f32::from_bits(far)];
    let coordinates = Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16])?;
    let off = (1, [1; 3]);
    let idle = Stage::new(off, off, None, coordinates, ([0.0; 4], [0.0; 2]))?;
    let mut stages = std::array::from_fn(|_| idle.clone());
    let texture = match scene.texture {
        Some(Picture { width, height, pitch, texels, format, key }) => Some(Texture {
            level: Level { width, height, pitch, texels },
            smaller: Vec::new(),
            format,
            palette: &[],
            address: [Address::of(scene.word(13))?, Address::of(scene.word(14))?],
            border: scene.word(15),
            filter: Filter::eight(FilterCodes { mag: scene.word(16), min: scene.word(17), most: 1 }),
            mips: None,
            body: Body::Flat,
            subtexel: Generation::Seven,
            key: key.filter(|_| on(41)),
        }),
        None => None,
    };
    let color = (scene.word(1), [1, scene.word(2), scene.word(3)]);
    let alpha = (scene.word(4), [1, scene.word(5), scene.word(6)]);
    if let Some(first) = stages.first_mut() {
        *first = Stage::new(color, alpha, texture, coordinates, ([0.0; 4], [0.0; 2]))?;
    }
    let output = Output {
        specular: on(29),
        fog: if on(28) { Some(Fog { mode: space::fog_mode(scene.states, scene.state(35))?, far: false, color: scene.state(34) }) } else { None },
        alpha: if on(15) { Some(AlphaTest { compare: Compare::of(scene.state(25))?, reference: low(24) }) } else { None },
        depth: if scene.depth.is_some() && on(7) { Some(Depth { compare: Compare::of(scene.state(23))?, write: on(14) }) } else { None },
        stencil: (scene.depth.is_some_and(HalDepth::has_stencil) && on(52)).then(|| stencil_of(scene.states)),
        blend: if on(27) { Some(Blend::eight(BlendCodes { source: scene.state(19), target: scene.state(20), mix: 1 })?) } else { None },
        lanes: 0xf,
        range,
    };
    let narrow = |value: u32| u16::try_from(value).ok();
    Some(Pipeline {
        stages,
        factor: scene.state(60),
        shader: None,
        flat: scene.state(9) == 1,
        cull: Cull::of(scene.state(22)),
        wraps: [0; 8],
        fill: Fill::of(scene.state(8))?,
        view: View { x: narrow(x)?, y: narrow(y)?, width: narrow(width)?, height: narrow(height)?, near: range[0], far: range[1] },
        space: Space { worlds: Vec::new(), view: [0.0; 16], projection: [0.0; 16], local: false, unit: false, light: None, haze: None, planes: Vec::new() },
        points: PointRule { size: 1.0, range: [1.0, 1.0], scale: None, sprite: false },
        output,
        generation: Generation::Seven,
    })
}

#[cfg(test)]
mod tests;
