//! 文脈の状態。glPushAttrib の組 ([`Group`]) ごとに型を分け、積むときも戻すときも組の型のまま写す。
//! 新しい欄はどれかの組の型に置くしかないので、戻し忘れは書けない。

use sake_geom::Point;
use sake_geom::Size;
use sake_save::Save;
use crate::enable::{Enables, Group, Mask};
use crate::error::GlError;
use crate::fog::Fog;
use crate::format::{Format, Kind, STENCIL_BITS};
use crate::light::Lighting;
use crate::names::{Compare, DestFactor, Face, HintMode, HintTarget, LogicOp, MatrixMode, PolygonMode, Shade, Side, SourceFactor, StencilOp, Winding};
use crate::pixel::Transfer;
use crate::raster::Raster;
use crate::blending::Modern;
use crate::texture::blend::Env;
use crate::texture::coords::Gens;

/// 今の値 (GL_CURRENT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Current {
    /// 色。
    #[save(1)]
    pub color: [f32; 4],
    /// 色の番号。
    #[save(2)]
    pub index: f32,
    /// 法線。
    #[save(3)]
    pub normal: [f32; 3],
    /// テクスチャの座標。
    #[save(4)]
    pub coords: [f32; 4],
    /// 辺の印 (glEdgeFlag のバイトのまま。0 でなければ辺)。
    #[save(5)]
    pub edge: u8,
    /// ラスタの位置。
    #[save(6)]
    pub raster: Raster,
    /// 単位 1 のテクスチャの座標 ([`Current::coords`] は単位 0)。
    #[save(7, absent = FIRST_COORDS)]
    pub second: [f32; 4],
}

impl Current {
    /// 単位の語 `unit` のテクスチャの座標を置く。単位の外の語は何もしない (実機は誤りを立てない)。
    pub(crate) const fn set_unit_coords(&mut self, unit: u32, coords: [f32; 4]) {
        match unit {
            TEXTURE0 => self.coords = coords,
            TEXTURE1 => self.second = coords,
            _ => {}
        }
    }
}

/// テクスチャの座標の初めの値。
pub const FIRST_COORDS: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// 線 (GL_LINE_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Line {
    /// 太さ。
    #[save(1)]
    pub width: f32,
    /// 破線の繰り返し (1 から 255)。
    #[save(2)]
    pub factor: u8,
    /// 破線の模様。
    #[save(3)]
    pub pattern: u16,
}

/// 多角形 (GL_POLYGON_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Polygon {
    /// 描かない面。
    #[save(1)]
    pub cull: Face,
    /// 表の回り。
    #[save(2)]
    pub front: Winding,
    /// 表と裏の描き方。
    #[save(3)]
    pub modes: [PolygonMode; 2],
    /// 奥行きのずれの傾きの係数。
    #[save(4)]
    pub offset_factor: f32,
    /// 奥行きのずれの定数の係数。
    #[save(5)]
    pub offset_units: f32,
}

/// 奥行きの面 (GL_DEPTH_BUFFER_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct DepthBuffer {
    /// 比べ方。
    #[save(1)]
    pub compare: Compare,
    /// 書くか (glDepthMask のバイトのまま。0 でなければ書く)。
    #[save(2)]
    pub write: u8,
    /// 消す値 (倍精度のまま覚える)。
    #[save(3)]
    pub clear: f64,
}

/// ステンシルの面 (GL_STENCIL_BUFFER_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct StencilBuffer {
    /// 比べ方。
    #[save(1)]
    pub compare: Compare,
    /// 比べる値。
    #[save(2)]
    pub reference: u8,
    /// 比べるビット。
    #[save(3)]
    pub mask: u8,
    /// 比べに負けた・奥行きに負けた・両方に勝ったときの書き換え方。
    #[save(4)]
    pub operations: [StencilOp; 3],
    /// 書くビット。
    #[save(5)]
    pub write: u8,
    /// 消す値。
    #[save(6)]
    pub clear: u8,
}

/// 窓 (GL_VIEWPORT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Viewport {
    /// 左下と大きさ。
    #[save(1)]
    pub area: Area,
    /// 手前と奥の奥行き。
    #[save(2)]
    pub depth: [f32; 2],
}

/// 左下と大きさ (glViewport・glScissor)。大きさは負にならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Area {
    /// 左。
    #[save(1)]
    pub x: i32,
    /// 下。
    #[save(2)]
    pub y: i32,
    /// 幅。
    #[save(3)]
    pub width: u32,
    /// 高さ。
    #[save(4)]
    pub height: u32,
}

/// 描ける窓の最も大きい幅と高さ (GL_MAX_VIEWPORT_DIMS)。
pub const MAX_VIEWPORT: u32 = 16384;

impl Area {
    /// glViewport・glScissor の引数の範囲。
    ///
    /// # 契約
    /// - 拒む: 幅か高さが負なら [`GlError::InvalidValue`]
    /// - 後: 引数のままの範囲 @test(areas_have_no_negative_size)
    pub fn new(Point { x, y }: Point<i32>, Size { width, height }: Size<i32>) -> Result<Area, GlError> {
        let size = |value: i32| u32::try_from(value).map_err(|_| GlError::InvalidValue);
        Ok(Area { x, y, width: size(width)?, height: size(height)? })
    }

    /// 大きさを [`MAX_VIEWPORT`] までにした範囲。
    ///
    /// # 契約
    /// - 後: 幅と高さは [`MAX_VIEWPORT`] 以下 @test(areas_have_no_negative_size)
    #[must_use]
    pub fn held(self) -> Area {
        Area { width: self.width.min(MAX_VIEWPORT), height: self.height.min(MAX_VIEWPORT), ..self }
    }
}

/// 色の面 (GL_COLOR_BUFFER_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct ColorBuffer {
    /// glDrawBuffer。
    #[save(1)]
    pub draw: Side,
    /// アルファの比べ方と値。
    #[save(2)]
    pub alpha: (Compare, f32),
    /// 混ぜる係数。
    #[save(3)]
    pub blend: (SourceFactor, DestFactor),
    /// ビットの演算。
    #[save(4)]
    pub logic: LogicOp,
    /// 書く成分 (glColorMask のバイトのまま。0 でなければ書く)。
    #[save(5)]
    pub mask: [u8; 4],
    /// 書く色の番号のビット。
    #[save(6)]
    pub index_mask: u32,
    /// 消す色。
    #[save(7)]
    pub clear: [f32; 4],
    /// 消す色の番号。
    #[save(8)]
    pub clear_index: f32,
    /// 2.x の混ぜ方。
    #[save(9, absent = Modern::START)]
    pub modern: Modern,
}

/// 品質の望み (glHint)。対象ごとに一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hints {
    /// GL_PERSPECTIVE_CORRECTION_HINT。
    #[save(1)]
    perspective: HintMode,
    /// GL_POINT_SMOOTH_HINT。
    #[save(2)]
    point: HintMode,
    /// GL_LINE_SMOOTH_HINT。
    #[save(3)]
    line: HintMode,
    /// GL_POLYGON_SMOOTH_HINT。
    #[save(4)]
    polygon: HintMode,
    /// GL_FOG_HINT。
    #[save(5)]
    fog: HintMode,
}

impl Hints {
    /// 作ったときの値。
    const START: Hints = Hints { perspective: HintMode::DontCare, point: HintMode::DontCare, line: HintMode::DontCare, polygon: HintMode::DontCare, fog: HintMode::DontCare };

    /// 対象 `target` の望み。
    ///
    /// # 契約
    /// - 後: 最後に [`Hints::set`] した値 @kani(gl_command_hint)
    #[must_use]
    pub const fn get(&self, target: HintTarget) -> HintMode {
        match target {
            HintTarget::PerspectiveCorrection => self.perspective,
            HintTarget::PointSmooth => self.point,
            HintTarget::LineSmooth => self.line,
            HintTarget::PolygonSmooth => self.polygon,
            HintTarget::Fog => self.fog,
        }
    }

    /// 対象 `target` の望みを `mode` にする。
    ///
    /// # 契約
    /// - 後: `target` の望みだけが変わる @kani(gl_command_hint)
    pub const fn set(&mut self, target: HintTarget, mode: HintMode) {
        match target {
            HintTarget::PerspectiveCorrection => self.perspective = mode,
            HintTarget::PointSmooth => self.point = mode,
            HintTarget::LineSmooth => self.line = mode,
            HintTarget::PolygonSmooth => self.polygon = mode,
            HintTarget::Fog => self.fog = mode,
        }
    }
}

/// 組ごとの状態。glPushAttrib が写して積む。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Groups {
    /// 機能の入り切り。
    #[save(1)]
    pub enables: Enables,
    /// 今の値。
    #[save(2)]
    pub current: Current,
    /// 点の大きさ (GL_POINT_BIT)。
    #[save(3)]
    pub point_size: f32,
    /// 線。
    #[save(4)]
    pub line: Line,
    /// 多角形。
    #[save(5)]
    pub polygon: Polygon,
    /// 面の中の色 (GL_LIGHTING_BIT)。
    #[save(6)]
    pub shade: Shade,
    /// 光と材質 (GL_LIGHTING_BIT)。
    #[save(7)]
    pub lighting: Lighting,
    /// 霧 (GL_FOG_BIT)。
    #[save(8)]
    pub fog: Fog,
    /// 画像の画素の変え方 (GL_PIXEL_MODE_BIT)。
    #[save(9)]
    pub transfer: Transfer,
    /// 奥行きの面。
    #[save(10)]
    pub depth: DepthBuffer,
    /// 累積の面を消す値 (GL_ACCUM_BUFFER_BIT)。
    #[save(11)]
    pub clear_accum: [f32; 4],
    /// ステンシルの面。
    #[save(12)]
    pub stencil: StencilBuffer,
    /// 窓。
    #[save(13)]
    pub viewport: Viewport,
    /// 切り取る面の、目の座標の式 (GL_TRANSFORM_BIT)。
    #[save(14)]
    pub planes: [[f32; 4]; 6],
    /// 読む面 (GL_PIXEL_MODE_BIT)。
    #[save(15)]
    pub read: Side,
    /// 行列の種類 (GL_TRANSFORM_BIT)。
    #[save(16)]
    pub matrix: MatrixMode,
    /// 色の面。
    #[save(17)]
    pub color: ColorBuffer,
    /// 望み (GL_HINT_BIT)。[`HintTarget::ALL`] の並び。
    #[save(18)]
    pub hints: Hints,
    /// 切り抜きの矩形 (GL_SCISSOR_BIT)。
    #[save(19)]
    pub scissor: Area,
    /// 多角形の模様 (GL_POLYGON_STIPPLE_BIT)。下からの行ごとに、左の画素が下のビット。
    #[save(20)]
    pub stipple: [u32; 32],
    /// テクスチャの色との合わせ方 (GL_TEXTURE_BIT)。
    #[save(21, absent = Env::START)]
    pub env: Env,
    /// テクスチャの座標の作り方 (GL_TEXTURE_BIT)。
    #[save(22, absent = Gens::START)]
    pub gens: Gens,
    /// リストの名前の基 (GL_LIST_BIT)。
    #[save(23, absent = 0)]
    pub list_base: u32,
    /// 今のテクスチャの単位と、他方の単位の状態。
    #[save(24, absent = Unit::START)]
    pub other: Unit,
    /// ドライバーのある機械の文脈か。GDI Generic のバイトで丸める速い道を使わない。
    #[save(25, absent = false)]
    pub exact: bool,
}

/// GL_TEXTURE0。
pub const TEXTURE0: u32 = 0x84c0;

/// GL_TEXTURE1。
pub const TEXTURE1: u32 = 0x84c1;

/// テクスチャの単位の数。OpenGL 2.x の下限で、masu と同じ。
pub const UNITS: u32 = 2;

/// 二つの単位のうち、今の単位でない方の状態と、今の単位の番号。今の単位の状態は [`Groups`] の欄にある。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Unit {
    /// 今の単位 (0 か 1)。
    #[save(1)]
    pub active: u32,
    /// 単位ごとの機能の入り切り。
    #[save(2)]
    pub enables: Enables,
    /// 色との合わせ方。
    #[save(3)]
    pub env: Env,
    /// 座標の作り方。
    #[save(4)]
    pub gens: Gens,
}

impl Unit {
    /// 作ったときの値。
    pub const START: Unit = Unit { active: 0, enables: Enables::NONE, env: Env::START, gens: Gens::START };
}

impl Groups {
    /// 見える範囲と切り取る範囲を、幅 `width` 高さ `height` の面いっぱいにする。
    ///
    /// # 契約
    /// - 後: 2 つの範囲だけが変わる。奥行きの範囲は残る @test(placing_keeps_the_depth_range)
    #[flux_rs::spec(fn(&mut Self, Size<u32>))]
    pub fn place(&mut self, Size { width, height }: Size<u32>) {
        let area = Area { x: 0, y: 0, width, height };
        self.viewport.area = area.held();
        self.scissor = area;
    }

    /// 形式 `format` の、幅 `width`・高さ `height` の面に初めて付けた文脈の状態。
    ///
    /// # 契約
    /// - 後: 仕様の表 6.5 からの初めの値。色の番号の書くビットは、番号の形式なら色のビット数、他は 0 @test(contexts_start_as_measured)
    #[must_use]
    pub fn new(format: Format, Size { width, height }: Size<u32>) -> Groups {
        let area = Area { x: 0, y: 0, width, height };
        let index_mask = match format.kind {
            Kind::Index => format.index_mask(),
            Kind::Rgb | Kind::Rgba => 0,
        };
        let stencil = u8::MAX.unbounded_shr(u8::BITS.saturating_sub(u32::from(STENCIL_BITS)));
        Groups {
            enables: Enables::default(),
            current: Current { color: [1.0; 4], index: 1.0, normal: [0.0, 0.0, 1.0], coords: [0.0, 0.0, 0.0, 1.0], edge: 1, raster: Raster::at([0.0; 3], 1.0, height), second: FIRST_COORDS },
            point_size: 1.0,
            line: Line { width: 1.0, factor: 1, pattern: 0xffff },
            polygon: Polygon { cull: Face::Back, front: Winding::Ccw, modes: [PolygonMode::Fill; 2], offset_factor: 0.0, offset_units: 0.0 },
            env: Env::START,
            gens: Gens::START,
            shade: Shade::Smooth,
            lighting: Lighting::new(format),
            fog: Fog::START,
            transfer: Transfer::START,
            depth: DepthBuffer { compare: Compare::Less, write: 1, clear: 1.0 },
            clear_accum: [0.0; 4],
            stencil: StencilBuffer { compare: Compare::Always, reference: 0, mask: stencil, operations: [StencilOp::Keep; 3], write: stencil, clear: 0 },
            viewport: Viewport { area: area.held(), depth: [0.0, 1.0] },
            planes: [[0.0; 4]; 6],
            read: format.shown(),
            matrix: MatrixMode::Modelview,
            color: ColorBuffer {
                alpha: (Compare::Always, 0.0),
                blend: (SourceFactor::One, DestFactor::Zero),
                draw: format.shown(),
                logic: LogicOp::Copy,
                mask: [1; 4],
                index_mask,
                clear: [0.0; 4],
                clear_index: 0.0,
                modern: Modern::START,
            },
            hints: Hints::START,
            scissor: area,
            stipple: [u32::MAX; 32],
            list_base: 0,
            other: Unit::START,
            exact: false,
        }
    }

    /// 今の単位を他方に替える。単位ごとの状態を入れ替える。
    ///
    /// # 契約
    /// - 後: 二度呼べば元に戻る @test(sake-gl state::random::units_swap_back)
    pub const fn switch_unit(&mut self) {
        self.enables.trade_units(&mut self.other.enables);
        core::mem::swap(&mut self.env, &mut self.other.env);
        core::mem::swap(&mut self.gens, &mut self.other.gens);
        self.other.active ^= 1;
    }

    /// `mask` の組を `saved` に戻す。
    ///
    /// # 契約
    /// - 後: `mask` の組は `saved` の値、他は元のまま @test(pops_restore_only_the_mask)
    pub fn restore(&mut self, saved: &Groups, mask: Mask) {
        // 積んだものの単位の並びを、今の単位に合わせてから戻す。
        let mut saved = *saved;
        if saved.other.active != self.other.active {
            saved.switch_unit();
        }
        // 全ての欄を名前で受け取るので、欄を足して組を書かなければコンパイルできない。
        let Groups { enables, current, point_size, line, polygon, shade, lighting, fog, transfer, depth, clear_accum, stencil, viewport, planes, read, matrix, color, hints, scissor, stipple, env, gens, list_base, other, exact: _ } = saved;
        self.enables.restore(enables, mask);
        self.other.enables.restore(other.enables, mask);
        back(mask, Group::Texture, &mut self.other.env, other.env);
        back(mask, Group::Texture, &mut self.other.gens, other.gens);
        back(mask, Group::Current, &mut self.current, current);
        back(mask, Group::Point, &mut self.point_size, point_size);
        back(mask, Group::Line, &mut self.line, line);
        back(mask, Group::Polygon, &mut self.polygon, polygon);
        back(mask, Group::Lighting, &mut self.shade, shade);
        back(mask, Group::Lighting, &mut self.lighting, lighting);
        back(mask, Group::Fog, &mut self.fog, fog);
        back(mask, Group::PixelMode, &mut self.transfer, transfer);
        back(mask, Group::DepthBuffer, &mut self.depth, depth);
        back(mask, Group::AccumBuffer, &mut self.clear_accum, clear_accum);
        back(mask, Group::StencilBuffer, &mut self.stencil, stencil);
        back(mask, Group::Viewport, &mut self.viewport, viewport);
        back(mask, Group::Transform, &mut self.planes, planes);
        back(mask, Group::PixelMode, &mut self.read, read);
        back(mask, Group::Transform, &mut self.matrix, matrix);
        back(mask, Group::ColorBuffer, &mut self.color, color);
        back(mask, Group::Hint, &mut self.hints, hints);
        back(mask, Group::Scissor, &mut self.scissor, scissor);
        back(mask, Group::Texture, &mut self.env, env);
        back(mask, Group::Texture, &mut self.gens, gens);
        back(mask, Group::PolygonStipple, &mut self.stipple, stipple);
        back(mask, Group::List, &mut self.list_base, list_base);
    }
}

/// 組 `group` を戻すなら `slot` を `saved` にする。
///
/// # 契約
/// - 後: `mask` に `group` があれば `slot` は `saved`、無ければ元のまま @test(pops_restore_only_the_mask)
fn back<T>(mask: Mask, group: Group, slot: &mut T, saved: T) {
    if mask.has(group) {
        *slot = saved;
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Point;
    use sake_geom::Size;
    use super::{Area, Groups, MAX_VIEWPORT};
    use crate::enable::Mask;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::texture::blend::Blend;
    use crate::names::{HintMode, HintTarget, MatrixMode, PolygonMode, Shade};

    fn groups(number: u32) -> Groups {
        Groups::new(Number::new(number).unwrap().format(), Size { width: 16, height: 16 })
    }

    #[test]
    fn placing_keeps_the_depth_range() {
        let mut placed = groups(1);
        placed.viewport.depth = [1.0, 0.0];
        placed.place(Size { width: 8, height: 4 });
        assert_eq!((placed.viewport.area.width, placed.scissor.height, placed.viewport.depth), (8, 4, [1.0, 0.0]));
    }

    #[test]
    fn contexts_start_as_measured() {
        assert_eq!((groups(1).color.index_mask, groups(9).color.index_mask, groups(29).color.index_mask), (0, 0xff, 0xff));
        assert_eq!((groups(1).stencil.mask, groups(1).viewport.area.width), (0xff, 16));
    }

    #[test]
    fn areas_have_no_negative_size() {
        assert_eq!(Area::new(Point { x: -3, y: -4 }, Size { width: 0, height: 20_000 }).unwrap().held(), Area { x: -3, y: -4, width: 0, height: MAX_VIEWPORT });
        assert_eq!((Area::new(Point { x: 0, y: 0 }, Size { width: -1, height: 0 }), Area::new(Point { x: 0, y: 0 }, Size { width: 0, height: -1 })), (Err(GlError::InvalidValue), Err(GlError::InvalidValue)));
    }

    /// 組のビットごとに、変わった欄だけが戻る。
    #[test]
    fn pops_restore_only_the_mask() {
        let saved = groups(1);
        let mut changed = saved;
        changed.current.index = 5.0;
        changed.point_size = 5.0;
        changed.line.width = 5.0;
        changed.polygon.modes = [PolygonMode::Line; 2];
        changed.shade = Shade::Flat;
        changed.lighting.two_sided = true;
        changed.fog.density = 5.0;
        changed.transfer.map_color = true;
        changed.depth.write = 0;
        changed.clear_accum = [1.0; 4];
        changed.stencil.clear = 5;
        changed.viewport.depth = [1.0, 0.0];
        changed.matrix = MatrixMode::Texture;
        changed.color.clear = [1.0; 4];
        changed.hints.set(HintTarget::Fog, HintMode::Nicest);
        changed.scissor.x = 5;
        changed.stipple = [5; 32];
        changed.list_base = 7;
        changed.env.mode = Blend::Replace;
        let mut all = changed;
        all.restore(&saved, Mask(u32::MAX));
        assert_eq!(all, saved);
        let restored = (0..20).filter(|bit| {
            let mut one = changed;
            one.restore(&saved, Mask(1 << bit));
            one != changed
        });
        assert_eq!(restored.collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 17, 18, 19]);
    }
}

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;
    use sake_geom::Size;

    use super::Groups;
    use crate::enable::Cap;
    use crate::format::Number;

    proptest! {
        #[test]
        fn units_swap_back(first in any::<bool>(), second in any::<bool>(), blend in any::<bool>()) {
            let mut groups = Groups::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
            groups.enables.switch(Cap::Texture2d, first);
            groups.other.enables.switch(Cap::Texture2d, second);
            groups.enables.switch(Cap::Blend, blend);
            let before = groups;
            groups.switch_unit();
            prop_assert_eq!([groups.enables.has(Cap::Texture2d), groups.enables.has(Cap::Blend)], [second, blend]);
            groups.switch_unit();
            prop_assert_eq!(groups, before);
        }
    }
}
