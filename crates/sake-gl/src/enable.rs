//! glEnable で切り替える機能と、glPushAttrib の組。

use sake_save::Save;
use crate::names::gl_enum;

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
}

/// glPushAttrib の引数 (組の集まり)。知らないビットは無視する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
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
    }
}

impl Cap {
    /// `mask` の組で戻る機能か。
    ///
    /// # 契約
    /// - 後: [`Group::Enable`] か [`Cap::group`] を含むか。GL_POLYGON_STIPPLE は [`Group::PolygonStipple`] でも戻る @test(pops_restore_the_caps_of_the_mask)
    const fn restored(self, mask: Mask) -> bool {
        mask.has(Group::Enable) || mask.has(self.group()) || (matches!(self, Cap::PolygonStipple) && mask.has(Group::PolygonStipple))
    }

    /// この機能を持つ組 ([`Group::Enable`] の他に)。
    ///
    /// # 契約
    /// - 後: 仕様の表 6.5 の組 @test(caps_have_one_group)
    #[must_use]
    pub const fn group(self) -> Group {
        match self {
            Cap::PointSmooth => Group::Point,
            Cap::LineSmooth | Cap::LineStipple => Group::Line,
            Cap::PolygonSmooth | Cap::PolygonStipple | Cap::CullFace | Cap::PolygonOffsetPoint | Cap::PolygonOffsetLine | Cap::PolygonOffsetFill => Group::Polygon,
            Cap::Lighting | Cap::ColorMaterial | Cap::Light0 | Cap::Light1 | Cap::Light2 | Cap::Light3 | Cap::Light4 | Cap::Light5 | Cap::Light6 | Cap::Light7 => Group::Lighting,
            Cap::Fog => Group::Fog,
            Cap::DepthTest => Group::DepthBuffer,
            Cap::StencilTest => Group::StencilBuffer,
            Cap::Normalize | Cap::ClipPlane0 | Cap::ClipPlane1 | Cap::ClipPlane2 | Cap::ClipPlane3 | Cap::ClipPlane4 | Cap::ClipPlane5 => Group::Transform,
            Cap::AlphaTest | Cap::Dither | Cap::Blend | Cap::IndexLogicOp | Cap::ColorLogicOp => Group::ColorBuffer,
            Cap::ScissorTest => Group::Scissor,
            Cap::TextureGenS | Cap::TextureGenT | Cap::TextureGenR | Cap::TextureGenQ | Cap::Texture1d | Cap::Texture2d => Group::Texture,
            Cap::AutoNormal | Cap::Map1Color4 | Cap::Map1Index | Cap::Map1Normal | Cap::Map1TextureCoord1 | Cap::Map1TextureCoord2 | Cap::Map1TextureCoord3 | Cap::Map1TextureCoord4 | Cap::Map1Vertex3 | Cap::Map1Vertex4 | Cap::Map2Color4 | Cap::Map2Index | Cap::Map2Normal | Cap::Map2TextureCoord1 | Cap::Map2TextureCoord2 | Cap::Map2TextureCoord3 | Cap::Map2TextureCoord4 | Cap::Map2Vertex3 | Cap::Map2Vertex4 => Group::Eval,
        }
    }
}

/// 機能ごとの入り切り。[`Cap`] の並びの番号のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Enables(u64);

// 一つの機能に一つのビット。
const _: () = assert!(Cap::ALL.len() <= 64, "機能の数が 64 ビットに収まらない");

/// 1 変数と 2 変数の評価器の機能のビット。
const EVALUATORS: [u64; 2] = [Enables::family(Cap::ALL, 0xd90), Enables::family(Cap::ALL, 0xdb0)];

impl Default for Enables {
    /// 作ったときは GL_DITHER だけが入っている。
    fn default() -> Enables {
        let mut enables = Enables(0);
        enables.set(Cap::Dither, true);
        enables
    }
}

impl Enables {
    /// 機能 `cap` のビット。
    ///
    /// # 契約
    /// - 後: [`Cap::ALL`] の並びの番号のビット一つ @test(each_cap_is_its_own_switch)
    const fn bit(cap: Cap) -> u64 {
        1u64.rotate_left(cap.index())
    }

    /// 機能の並び `rest` のうち、語が `first` から続く評価器のビット。
    ///
    /// # 契約
    /// - 後: `first` から `first + 8` の語の機能のビットだけが立つ @test(the_last_evaluator_stays)
    const fn family(rest: &[Cap], first: u32) -> u64 {
        match rest.split_first() {
            Some((cap, rest)) => Enables::family(rest, first) | if first <= cap.word() && cap.word() <= first | 8 { Enables::bit(*cap) } else { 0 },
            None => 0,
        }
    }

    /// 機能 `cap` が入っているか。
    ///
    /// # 契約
    /// - 後: 最後に [`Enables::set`] した値 @test(each_cap_is_its_own_switch)
    #[must_use]
    pub const fn has(self, cap: Cap) -> bool {
        self.0 & Enables::bit(cap) != 0
    }

    /// 何も入っていない。
    pub const NONE: Enables = Enables(0);

    /// テクスチャの単位ごとに持つ機能のビット。
    const PER_UNIT: u64 = Enables::bit(Cap::Texture1d) | Enables::bit(Cap::Texture2d) | Enables::bit(Cap::TextureGenS) | Enables::bit(Cap::TextureGenT) | Enables::bit(Cap::TextureGenR) | Enables::bit(Cap::TextureGenQ);

    /// 単位ごとに持つ機能を `other` と入れ替える。`other` は単位ごとの機能だけを持つ。
    ///
    /// # 契約
    /// - 後: 他の機能は変わらない @test(sake-gl state::random::units_swap_back)
    pub const fn trade_units(&mut self, other: &mut Enables) {
        let mine = self.0 & Enables::PER_UNIT;
        self.0 = self.0 & !Enables::PER_UNIT | other.0;
        other.0 = mine;
    }

    /// 機能 `cap` を入れるか切る (glEnable と glDisable)。1 変数か 2 変数の評価器の、最後に入っている一つは切れない (Windows の
    /// 振る舞い。guest/glset.golden の cap と attrib)。
    ///
    /// # 契約
    /// - 後: `cap` だけが `on` になる。切ると同じ変数の数の評価器が全て切れるなら何も変わらない @test(each_cap_is_its_own_switch) @test(the_last_evaluator_stays) @test(sake::guests glset::the_default_host_matches_windows)
    pub fn switch(&mut self, cap: Cap, on: bool) {
        let mut next = *self;
        next.set(cap, on);
        let kept = EVALUATORS.into_iter().any(|family| self.0 & family != 0 && next.0 & family == 0);
        if !kept {
            *self = next;
        }
    }

    /// 機能 `cap` を `on` にする。
    ///
    /// # 契約
    /// - 後: `cap` だけが `on` になる @test(each_cap_is_its_own_switch)
    const fn set(&mut self, cap: Cap, on: bool) {
        let bit = Enables::bit(cap);
        self.0 = if on { self.0 | bit } else { self.0 & !bit };
    }

    /// `mask` の組 ([`Group::Enable`] なら全て) の機能を `saved` の値に戻す。
    ///
    /// # 契約
    /// - 後: 組の機能は `saved` の値、他は元のまま @test(pops_restore_the_caps_of_the_mask)
    pub(crate) fn restore(&mut self, saved: Enables, mask: Mask) {
        for cap in Cap::ALL {
            if cap.restored(mask) {
                self.set(*cap, saved.has(*cap));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cap, Enables, Group, Mask};

    #[test]
    fn caps_have_one_group() {
        for cap in Cap::ALL {
            assert_eq!(Cap::new(cap.word()), Some(*cap));
            assert_eq!((0..20).filter(|bit| Mask(1 << bit).has(cap.group())).count(), 1);
            assert!(!Mask(0).has(cap.group()) && cap.group() != Group::Enable);
        }
        assert_eq!(Cap::new(0x8074), None);
    }

    #[test]
    fn the_last_evaluator_stays() {
        for (first, second) in [(Cap::Map1Color4, Cap::Map1Vertex4), (Cap::Map2Color4, Cap::Map2Vertex4)] {
            let mut enables = Enables(0);
            enables.switch(first, true);
            enables.switch(first, false);
            assert!(enables.has(first));
            enables.switch(second, true);
            enables.switch(first, false);
            enables.switch(second, false);
            assert_eq!([first, second].map(|cap| enables.has(cap)), [false, true]);
            // 戻すときは全て切れる。
            enables.restore(Enables(0), Mask(0x1_0000));
            assert_eq!(enables, Enables(0));
        }
    }

    #[test]
    fn each_cap_is_its_own_switch() {
        assert!(Cap::ALL.iter().all(|cap| Enables::default().has(*cap) == (*cap == Cap::Dither)));
        for cap in Cap::ALL {
            let mut enables = Enables(0);
            enables.set(*cap, true);
            assert!(Cap::ALL.iter().all(|other| enables.has(*other) == (other == cap)));
            enables.set(*cap, false);
            assert_eq!(enables, Enables(0));
        }
    }

    #[test]
    fn pops_restore_the_caps_of_the_mask() {
        let mut saved = Enables(0);
        saved.set(Cap::Fog, true);
        saved.set(Cap::Blend, true);
        let mut now = Enables::default();
        now.restore(saved, Mask(0x80));
        assert!(now.has(Cap::Fog) && now.has(Cap::Dither) && !now.has(Cap::Blend));
        now.restore(saved, Mask(0x2000));
        assert_eq!(now, saved);
        for (mask, on) in [(0x8, true), (0x10, true), (0x4, false)] {
            saved.set(Cap::PolygonStipple, true);
            now.set(Cap::PolygonStipple, false);
            now.restore(saved, Mask(mask));
            assert_eq!(now.has(Cap::PolygonStipple), on);
        }
    }
}
