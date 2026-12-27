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
                $name::new(u32::load(input)?).ok_or(sake_save::LoadError::Malformed)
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

mod state;
pub use state::{HintMode, HintTarget, MatrixMode, PolygonMode, Shade, Side, Winding};

#[cfg(test)]
mod tests;
