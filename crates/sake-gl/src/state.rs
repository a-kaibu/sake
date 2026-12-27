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

mod current;

pub use current::{Current, FIRST_COORDS};

mod parts;

pub use parts::{Area, ColorBuffer, DepthBuffer, Hints, Line, MAX_VIEWPORT, Polygon, StencilBuffer, Viewport};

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
mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
