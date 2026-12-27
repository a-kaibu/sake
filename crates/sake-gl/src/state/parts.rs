//! 状態の組ごとの欄。

use super::*;

/// 線 (GL_LINE_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Line {
    /// 太さ。
    pub width: f32,
    /// 破線の繰り返し (1 から 255)。
    pub factor: u8,
    /// 破線の模様。
    pub pattern: u16,
}

/// 多角形 (GL_POLYGON_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Polygon {
    /// 描かない面。
    pub cull: Face,
    /// 表の回り。
    pub front: Winding,
    /// 表と裏の描き方。
    pub modes: [PolygonMode; 2],
    /// 奥行きのずれの傾きの係数。
    pub offset_factor: f32,
    /// 奥行きのずれの定数の係数。
    pub offset_units: f32,
}

/// 奥行きの面 (GL_DEPTH_BUFFER_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct DepthBuffer {
    /// 比べ方。
    pub compare: Compare,
    /// 書くか (glDepthMask のバイトのまま。0 でなければ書く)。
    pub write: u8,
    /// 消す値 (倍精度のまま覚える)。
    pub clear: f64,
}

/// ステンシルの面 (GL_STENCIL_BUFFER_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct StencilBuffer {
    /// 比べ方。
    pub compare: Compare,
    /// 比べる値。
    pub reference: u8,
    /// 比べるビット。
    pub mask: u8,
    /// 比べに負けた・奥行きに負けた・両方に勝ったときの書き換え方。
    pub operations: [StencilOp; 3],
    /// 書くビット。
    pub write: u8,
    /// 消す値。
    pub clear: u8,
}

/// 窓 (GL_VIEWPORT_BIT)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Viewport {
    /// 左下と大きさ。
    pub area: Area,
    /// 手前と奥の奥行き。
    pub depth: [f32; 2],
}

/// 左下と大きさ (glViewport・glScissor)。大きさは負にならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Area {
    /// 左。
    pub x: i32,
    /// 下。
    pub y: i32,
    /// 幅。
    pub width: u32,
    /// 高さ。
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
    pub draw: Side,
    /// アルファの比べ方と値。
    pub alpha: (Compare, f32),
    /// 混ぜる係数。
    pub blend: (SourceFactor, DestFactor),
    /// ビットの演算。
    pub logic: LogicOp,
    /// 書く成分 (glColorMask のバイトのまま。0 でなければ書く)。
    pub mask: [u8; 4],
    /// 書く色の番号のビット。
    pub index_mask: u32,
    /// 消す色。
    pub clear: [f32; 4],
    /// 消す色の番号。
    pub clear_index: f32,
    /// 2.x の混ぜ方。
    pub modern: Modern,
}

/// 品質の望み (glHint)。対象ごとに一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hints {
    /// GL_PERSPECTIVE_CORRECTION_HINT。
    perspective: HintMode,
    /// GL_POINT_SMOOTH_HINT。
    point: HintMode,
    /// GL_LINE_SMOOTH_HINT。
    line: HintMode,
    /// GL_POLYGON_SMOOTH_HINT。
    polygon: HintMode,
    /// GL_FOG_HINT。
    fog: HintMode,
}

impl Hints {
    /// 作ったときの値。
    pub(super) const START: Hints = Hints { perspective: HintMode::DontCare, point: HintMode::DontCare, line: HintMode::DontCare, polygon: HintMode::DontCare, fog: HintMode::DontCare };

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
