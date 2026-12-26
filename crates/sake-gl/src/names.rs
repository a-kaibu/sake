//! OpenGL の列挙の語 (GLenum) の型。知らない語は型にならない。

/// 語と一対一の列挙型を作る。`new` が語から、`word` が語へ。
macro_rules! gl_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$about:meta])* $case:ident = $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($(#[$about])* $case,)+
        }

        /// 語で書く。
        impl sake_save::Save for $name {
            fn save(&self, out: &mut sake_save::Writer) {
                self.word().save(out);
            }

            fn load(input: sake_save::Input<'_>) -> Result<$name, sake_save::LoadError> {
                $name::new(u32::load(input)?).ok_or(sake_save::LoadError::Newer)
            }

            fn shape(shapes: &sake_save::shape::Shapes) -> sake_save::shape::Shape {
                u32::shape(shapes)
            }
        }

        impl $name {
            /// 全ての値 (書いた順)。
            pub const ALL: &'static [$name] = &[$($name::$case,)+];

            /// 語 `word` の値。
            ///
            /// # 契約
            /// - 拒む: この型の語でなければ `None`
            /// - 後: [`Self::word`] が `word` になる値 @test(words_name_their_values)
            ///
            /// 篩型で絞らない: ゲストの渡すどの語でも (知らない語は拒む)
            #[must_use]
            pub const fn new(word: u32) -> Option<Self> {
                match word {
                    $($word => Some($name::$case),)+
                    _ => None,
                }
            }

            /// この値の語。
            ///
            /// # 契約
            /// - 後: gl.h の語 @test(words_name_their_values)
            ///
            /// 篩型で絞らない: 決まった語の一つを返すだけ
            #[must_use]
            pub const fn word(self) -> u32 {
                match self {
                    $($name::$case => $word,)+
                }
            }

            /// [`Self::ALL`] の中の番号。場所はコンパイルのときに決まる。
            ///
            /// # 契約
            /// - 後: 書いた順の番号 @test(words_name_their_values)
            ///
            /// 篩型で絞らない: 決まった番号の一つを返すだけ
            #[must_use]
            pub const fn index(self) -> u32 {
                match self {
                    $($name::$case => const { Self::place(Self::ALL, $word) },)+
                }
            }

            /// 値の並び `rest` の中の、語 `word` の番号。
            ///
            /// # 契約
            /// - 後: 語の値より前にある値の数 @test(words_name_their_values)
            ///
            /// 篩型で絞らない: どの語でも (数えるだけ)
            const fn place(rest: &[Self], word: u32) -> u32 {
                match rest.split_first() {
                    Some((first, rest)) if first.word() != word => Self::place(rest, word).saturating_add(1),
                    Some(_) | None => 0,
                }
            }
        }
    };
}
pub(crate) use gl_enum;

gl_enum! {
    /// 頂点のつなぎ方 (glBegin)。
    Primitive {
        /// 点。
        Points = 0,
        /// 二つずつの線。
        Lines = 1,
        /// 閉じた折れ線。
        LineLoop = 2,
        /// 折れ線。
        LineStrip = 3,
        /// 三つずつの三角形。
        Triangles = 4,
        /// 帯の三角形。
        TriangleStrip = 5,
        /// 扇の三角形。
        TriangleFan = 6,
        /// 四つずつの四角形。
        Quads = 7,
        /// 帯の四角形。
        QuadStrip = 8,
        /// 多角形。
        Polygon = 9,
    }
}

gl_enum! {
    /// 比べ方 (glDepthFunc・glAlphaFunc・glStencilFunc)。
    Compare {
        /// 通さない。
        Never = 0x200,
        /// 小さい。
        Less = 0x201,
        /// 等しい。
        Equal = 0x202,
        /// 以下。
        Lequal = 0x203,
        /// 大きい。
        Greater = 0x204,
        /// 等しくない。
        Notequal = 0x205,
        /// 以上。
        Gequal = 0x206,
        /// いつも通す。
        Always = 0x207,
    }
}

gl_enum! {
    /// ステンシルの書き換え方 (glStencilOp)。
    StencilOp {
        /// 0 にする。
        Zero = 0,
        /// 変えない。
        Keep = 0x1e00,
        /// 比べる値にする。
        Replace = 0x1e01,
        /// 一つ増やす。
        Incr = 0x1e02,
        /// 一つ減らす。
        Decr = 0x1e03,
        /// ビットを反転する。
        Invert = 0x150a,
    }
}

gl_enum! {
    /// 描く側の混ぜる係数 (glBlendFunc の一つ目)。
    SourceFactor {
        /// 0。
        Zero = 0,
        /// 1。
        One = 1,
        /// 描く側のアルファ。
        SrcAlpha = 0x302,
        /// 1 から描く側のアルファを引いたもの。
        OneMinusSrcAlpha = 0x303,
        /// 描かれる側のアルファ。
        DstAlpha = 0x304,
        /// 1 から描かれる側のアルファを引いたもの。
        OneMinusDstAlpha = 0x305,
        /// 描かれる側の色。
        DstColor = 0x306,
        /// 1 から描かれる側の色を引いたもの。
        OneMinusDstColor = 0x307,
        /// 描く側のアルファと、1 から描かれる側のアルファを引いたものの小さい方。
        SrcAlphaSaturate = 0x308,
    }
}

gl_enum! {
    /// 描かれる側の混ぜる係数 (glBlendFunc の二つ目)。
    DestFactor {
        /// 0。
        Zero = 0,
        /// 1。
        One = 1,
        /// 描く側の色。
        SrcColor = 0x300,
        /// 1 から描く側の色を引いたもの。
        OneMinusSrcColor = 0x301,
        /// 描く側のアルファ。
        SrcAlpha = 0x302,
        /// 1 から描く側のアルファを引いたもの。
        OneMinusSrcAlpha = 0x303,
        /// 描かれる側のアルファ。
        DstAlpha = 0x304,
        /// 1 から描かれる側のアルファを引いたもの。
        OneMinusDstAlpha = 0x305,
    }
}

gl_enum! {
    /// ビットごとの演算 (glLogicOp)。
    LogicOp {
        /// 0。
        Clear = 0x1500,
        /// s と d の論理積。
        And = 0x1501,
        /// s と d の否定の論理積。
        AndReverse = 0x1502,
        /// s。
        Copy = 0x1503,
        /// s の否定と d の論理積。
        AndInverted = 0x1504,
        /// d。
        Noop = 0x1505,
        /// 排他的論理和。
        Xor = 0x1506,
        /// 論理和。
        Or = 0x1507,
        /// 論理和の否定。
        Nor = 0x1508,
        /// 排他的論理和の否定。
        Equiv = 0x1509,
        /// d の否定。
        Invert = 0x150a,
        /// s と d の否定の論理和。
        OrReverse = 0x150b,
        /// s の否定。
        CopyInverted = 0x150c,
        /// s の否定と d の論理和。
        OrInverted = 0x150d,
        /// 論理積の否定。
        Nand = 0x150e,
        /// 全てのビットが 1。
        Set = 0x150f,
    }
}

gl_enum! {
    /// 面 (glCullFace・glPolygonMode・glMaterial など)。
    Face {
        /// 表。
        Front = 0x404,
        /// 裏。
        Back = 0x405,
        /// 両方。
        FrontAndBack = 0x408,
    }
}

impl Face {
    /// 一つの面 `side` を含むか。
    ///
    /// # 契約
    /// - 後: 同じ面か、両方なら真 @test(tracked_colors_ignore_material_calls)
    #[must_use]
    pub(crate) const fn covers(self, side: Face) -> bool {
        matches!((self, side), (Face::FrontAndBack, _) | (Face::Front, Face::Front) | (Face::Back, Face::Back))
    }
}

gl_enum! {
    /// 表の頂点の回り (glFrontFace)。
    Winding {
        /// 時計回り。
        Cw = 0x900,
        /// 反時計回り。
        Ccw = 0x901,
    }
}

gl_enum! {
    /// 多角形の描き方 (glPolygonMode)。
    PolygonMode {
        /// 頂点だけ。
        Point = 0x1b00,
        /// 辺だけ。
        Line = 0x1b01,
        /// 中を塗る。
        Fill = 0x1b02,
    }
}

gl_enum! {
    /// 面の中の色 (glShadeModel)。
    Shade {
        /// 一つの頂点の色。
        Flat = 0x1d00,
        /// 頂点の色を滑らかにつなぐ。
        Smooth = 0x1d01,
    }
}

gl_enum! {
    /// 行列の種類 (glMatrixMode)。
    MatrixMode {
        /// 物の座標から目の座標へ。
        Modelview = 0x1700,
        /// 投影。
        Projection = 0x1701,
        /// テクスチャの座標。
        Texture = 0x1702,
    }
}

gl_enum! {
    /// glHint の相手。
    HintTarget {
        /// 遠近の補間。
        PerspectiveCorrection = 0xc50,
        /// 点の縁。
        PointSmooth = 0xc51,
        /// 線の縁。
        LineSmooth = 0xc52,
        /// 多角形の縁。
        PolygonSmooth = 0xc53,
        /// 霧。
        Fog = 0xc54,
    }
}

gl_enum! {
    /// 描く面と読む面 (glDrawBuffer・glReadBuffer)。
    Side {
        /// どこにも描かない。
        None = 0,
        /// 表の左。
        FrontLeft = 0x400,
        /// 表の右。
        FrontRight = 0x401,
        /// 裏の左。
        BackLeft = 0x402,
        /// 裏の右。
        BackRight = 0x403,
        /// 表。
        Front = 0x404,
        /// 裏。
        Back = 0x405,
        /// 左の全て。
        Left = 0x406,
        /// 右の全て。
        Right = 0x407,
        /// 左右と表裏の全て。
        FrontAndBack = 0x408,
        /// 0 番の補助の面。
        Aux0 = 0x409,
        /// 1 番の補助の面。
        Aux1 = 0x40a,
        /// 2 番の補助の面。
        Aux2 = 0x40b,
        /// 3 番の補助の面。
        Aux3 = 0x40c,
    }
}

gl_enum! {
    /// glHint の望み。
    HintMode {
        /// 任せる。
        DontCare = 0x1100,
        /// 速く。
        Fastest = 0x1101,
        /// きれいに。
        Nicest = 0x1102,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! round_trips {
        ($($name:ident),+) => {
            $(
                assert!($name::ALL.iter().all(|value| $name::new(value.word()) == Some(*value)));
                let words = (0..=0x2000).filter(|word| $name::new(*word).is_some()).count();
                assert_eq!(words, $name::ALL.len(), stringify!($name));
            )+
        };
    }

    #[test]
    fn words_name_their_values() {
        round_trips!(Primitive, Compare, StencilOp, SourceFactor, DestFactor, LogicOp, Face, Winding, PolygonMode, Shade, MatrixMode, HintTarget, HintMode, Side);
        assert_eq!(Compare::new(u32::MAX), None);
    }
}
