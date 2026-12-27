//! 状態を置く呼び出しが受け取る値の名前。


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
