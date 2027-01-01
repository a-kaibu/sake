//! glEnable で切り替える機能と、glPushAttrib の組。

use sake_save::Save;
use crate::names::gl_enum;

mod set;

pub use set::Enables;

/// glPushAttrib の組 (状態のまとまり)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// GL_CURRENT_BIT。
    Current,
    /// GL_POINT_BIT。
    Point,
    /// GL_LINE_BIT。
    Line,
    /// GL_POLYGON_BIT。
    Polygon,
    /// GL_POLYGON_STIPPLE_BIT。
    PolygonStipple,
    /// GL_PIXEL_MODE_BIT。
    PixelMode,
    /// GL_LIGHTING_BIT。
    Lighting,
    /// GL_FOG_BIT。
    Fog,
    /// GL_DEPTH_BUFFER_BIT。
    DepthBuffer,
    /// GL_ACCUM_BUFFER_BIT。
    AccumBuffer,
    /// GL_STENCIL_BUFFER_BIT。
    StencilBuffer,
    /// GL_VIEWPORT_BIT。
    Viewport,
    /// GL_TRANSFORM_BIT。
    Transform,
    /// GL_ENABLE_BIT (全ての機能)。
    Enable,
    /// GL_COLOR_BUFFER_BIT。
    ColorBuffer,
    /// GL_HINT_BIT。
    Hint,
    /// GL_EVAL_BIT。
    Eval,
    /// GL_LIST_BIT。
    List,
    /// GL_TEXTURE_BIT。
    Texture,
    /// GL_SCISSOR_BIT。
    Scissor,
    /// GL_MULTISAMPLE_BIT。
    Multisample,
}

/// glPushAttrib の引数 (組の集まり)。知らないビットは無視する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mask(pub u32);

impl Mask {
    /// 組 `group` を含むか。
    ///
    /// # 契約
    /// - 後: 組のビットが立っているか @test(caps_have_one_group)
    #[must_use]
    pub const fn has(self, group: Group) -> bool {
        let bit = match group {
            Group::Current => 0x1,
            Group::Point => 0x2,
            Group::Line => 0x4,
            Group::Polygon => 0x8,
            Group::PolygonStipple => 0x10,
            Group::PixelMode => 0x20,
            Group::Lighting => 0x40,
            Group::Fog => 0x80,
            Group::DepthBuffer => 0x100,
            Group::AccumBuffer => 0x200,
            Group::StencilBuffer => 0x400,
            Group::Viewport => 0x800,
            Group::Transform => 0x1000,
            Group::Enable => 0x2000,
            Group::ColorBuffer => 0x4000,
            Group::Hint => 0x8000,
            Group::Eval => 0x1_0000,
            Group::List => 0x2_0000,
            Group::Texture => 0x4_0000,
            Group::Scissor => 0x8_0000,
            Group::Multisample => 0x2000_0000,
        };
        self.0 & bit != 0
    }
}

gl_enum! {
    /// glEnable で切り替える機能。頂点の配列 (glEnableClientState) は含まない。
    Cap {
        /// 点の縁を滑らかにする。
        PointSmooth = 0xb10,
        /// 線の縁を滑らかにする。
        LineSmooth = 0xb20,
        /// 線を破線にする。
        LineStipple = 0xb24,
        /// 多角形の縁を滑らかにする。
        PolygonSmooth = 0xb41,
        /// 多角形に模様を抜く。
        PolygonStipple = 0xb42,
        /// 片方の面を描かない。
        CullFace = 0xb44,
        /// 光の計算。
        Lighting = 0xb50,
        /// 今の色を材質にする。
        ColorMaterial = 0xb57,
        /// 霧。
        Fog = 0xb60,
        /// 奥行きの比べ。
        DepthTest = 0xb71,
        /// ステンシルの比べ。
        StencilTest = 0xb90,
        /// 法線を長さ 1 にする。
        Normalize = 0xba1,
        /// アルファの比べ。
        AlphaTest = 0xbc0,
        /// 少ない色を散らす。
        Dither = 0xbd0,
        /// 混ぜる。
        Blend = 0xbe2,
        /// 色の番号のビットの演算。
        IndexLogicOp = 0xbf1,
        /// 色のビットの演算。
        ColorLogicOp = 0xbf2,
        /// 切り抜きの矩形。
        ScissorTest = 0xc11,
        /// テクスチャの座標 s を作る。
        TextureGenS = 0xc60,
        /// テクスチャの座標 t を作る。
        TextureGenT = 0xc61,
        /// テクスチャの座標 r を作る。
        TextureGenR = 0xc62,
        /// テクスチャの座標 q を作る。
        TextureGenQ = 0xc63,
        /// 曲面の法線を作る。
        AutoNormal = 0xd80,
        /// 1 変数の評価器の Color4。
        Map1Color4 = 0xd90,
        /// 1 変数の評価器の Index。
        Map1Index = 0xd91,
        /// 1 変数の評価器の Normal。
        Map1Normal = 0xd92,
        /// 1 変数の評価器の TextureCoord1。
        Map1TextureCoord1 = 0xd93,
        /// 1 変数の評価器の TextureCoord2。
        Map1TextureCoord2 = 0xd94,
        /// 1 変数の評価器の TextureCoord3。
        Map1TextureCoord3 = 0xd95,
        /// 1 変数の評価器の TextureCoord4。
        Map1TextureCoord4 = 0xd96,
        /// 1 変数の評価器の Vertex3。
        Map1Vertex3 = 0xd97,
        /// 1 変数の評価器の Vertex4。
        Map1Vertex4 = 0xd98,
        /// 2 変数の評価器の Color4。
        Map2Color4 = 0xdb0,
        /// 2 変数の評価器の Index。
        Map2Index = 0xdb1,
        /// 2 変数の評価器の Normal。
        Map2Normal = 0xdb2,
        /// 2 変数の評価器の TextureCoord1。
        Map2TextureCoord1 = 0xdb3,
        /// 2 変数の評価器の TextureCoord2。
        Map2TextureCoord2 = 0xdb4,
        /// 2 変数の評価器の TextureCoord3。
        Map2TextureCoord3 = 0xdb5,
        /// 2 変数の評価器の TextureCoord4。
        Map2TextureCoord4 = 0xdb6,
        /// 2 変数の評価器の Vertex3。
        Map2Vertex3 = 0xdb7,
        /// 2 変数の評価器の Vertex4。
        Map2Vertex4 = 0xdb8,
        /// 1 次元のテクスチャ。
        Texture1d = 0xde0,
        /// 2 次元のテクスチャ。
        Texture2d = 0xde1,
        /// 点で描く多角形の奥行きをずらす。
        PolygonOffsetPoint = 0x2a01,
        /// 線で描く多角形の奥行きをずらす。
        PolygonOffsetLine = 0x2a02,
        /// 0 番の切り取る面。
        ClipPlane0 = 0x3000,
        /// 1 番の切り取る面。
        ClipPlane1 = 0x3001,
        /// 2 番の切り取る面。
        ClipPlane2 = 0x3002,
        /// 3 番の切り取る面。
        ClipPlane3 = 0x3003,
        /// 4 番の切り取る面。
        ClipPlane4 = 0x3004,
        /// 5 番の切り取る面。
        ClipPlane5 = 0x3005,
        /// 6 番の切り取る面。
        ClipPlane6 = 0x3006,
        /// 7 番の切り取る面。
        ClipPlane7 = 0x3007,
        /// 0 番の光。
        Light0 = 0x4000,
        /// 1 番の光。
        Light1 = 0x4001,
        /// 2 番の光。
        Light2 = 0x4002,
        /// 3 番の光。
        Light3 = 0x4003,
        /// 4 番の光。
        Light4 = 0x4004,
        /// 5 番の光。
        Light5 = 0x4005,
        /// 6 番の光。
        Light6 = 0x4006,
        /// 7 番の光。
        Light7 = 0x4007,
        /// 塗る多角形の奥行きをずらす。
        PolygonOffsetFill = 0x8037,
        /// 複数の標本の面で、標本ごとに掛かるかを決める (GL_MULTISAMPLE)。初めは入っている。
        Multisample = 0x809d,
        /// 裏の面に頂点の段の裏の色を使う (GL_VERTEX_PROGRAM_TWO_SIDE)。
        VertexProgramTwoSide = 0x8643,
    }
}

impl Cap {
    /// 語 `word` の機能。`exact` でない文脈 (GDI Generic) には、後の版で足された両面の色と、6 番と 7 番の切り取る面と、GL_MULTISAMPLE が無い。
    ///
    /// # 契約
    /// - 後: [`Cap::new`] の答えから、`exact` でないときの両面の色と 6 番と 7 番の切り取る面を除いたもの (GL_MULTISAMPLE も除く) @test(caps_have_one_group)
    #[must_use]
    pub fn offered(word: u32, exact: bool) -> Option<Cap> {
        Cap::new(word).filter(|&cap| exact || !matches!(cap, Cap::VertexProgramTwoSide | Cap::ClipPlane6 | Cap::ClipPlane7 | Cap::Multisample))
    }

    /// `mask` の組で戻る機能か。
    ///
    /// # 契約
    /// - 後: [`Group::Enable`] か [`Cap::group`] を含むか。GL_POLYGON_STIPPLE は [`Group::PolygonStipple`] でも戻る @test(pops_restore_the_caps_of_the_mask)
    const fn restored(self, mask: Mask) -> bool {
        mask.has(Group::Enable) || matches!(self.group(), Some(group) if mask.has(group)) || (matches!(self, Cap::PolygonStipple) && mask.has(Group::PolygonStipple))
    }

    /// この機能を持つ組 ([`Group::Enable`] の他に)。Enable の組にしか無い機能は `None`。
    ///
    /// # 契約
    /// - 後: 仕様の表 6.5 の組 @test(caps_have_one_group)
    #[must_use]
    pub const fn group(self) -> Option<Group> {
        match self {
            Cap::PointSmooth => Some(Group::Point),
            Cap::LineSmooth | Cap::LineStipple => Some(Group::Line),
            Cap::PolygonSmooth | Cap::PolygonStipple | Cap::CullFace | Cap::PolygonOffsetPoint | Cap::PolygonOffsetLine | Cap::PolygonOffsetFill => Some(Group::Polygon),
            Cap::Lighting | Cap::ColorMaterial | Cap::Light0 | Cap::Light1 | Cap::Light2 | Cap::Light3 | Cap::Light4 | Cap::Light5 | Cap::Light6 | Cap::Light7 => Some(Group::Lighting),
            Cap::Fog => Some(Group::Fog),
            Cap::DepthTest => Some(Group::DepthBuffer),
            Cap::StencilTest => Some(Group::StencilBuffer),
            Cap::Normalize | Cap::ClipPlane0 | Cap::ClipPlane1 | Cap::ClipPlane2 | Cap::ClipPlane3 | Cap::ClipPlane4 | Cap::ClipPlane5 | Cap::ClipPlane6 | Cap::ClipPlane7 => Some(Group::Transform),
            Cap::AlphaTest | Cap::Dither | Cap::Blend | Cap::IndexLogicOp | Cap::ColorLogicOp => Some(Group::ColorBuffer),
            Cap::ScissorTest => Some(Group::Scissor),
            Cap::TextureGenS | Cap::TextureGenT | Cap::TextureGenR | Cap::TextureGenQ | Cap::Texture1d | Cap::Texture2d => Some(Group::Texture),
            Cap::VertexProgramTwoSide => None,
            Cap::Multisample => Some(Group::Multisample),
            Cap::AutoNormal | Cap::Map1Color4 | Cap::Map1Index | Cap::Map1Normal | Cap::Map1TextureCoord1 | Cap::Map1TextureCoord2 | Cap::Map1TextureCoord3 | Cap::Map1TextureCoord4 | Cap::Map1Vertex3 | Cap::Map1Vertex4 | Cap::Map2Color4 | Cap::Map2Index | Cap::Map2Normal | Cap::Map2TextureCoord1 | Cap::Map2TextureCoord2 | Cap::Map2TextureCoord3 | Cap::Map2TextureCoord4 | Cap::Map2Vertex3 | Cap::Map2Vertex4 => Some(Group::Eval),
        }
    }
}

#[cfg(test)]
mod tests;
