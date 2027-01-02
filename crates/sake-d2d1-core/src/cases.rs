//! d2d1 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d2d1 の、扱わない使い方。
    D2d1Case {
        NotObject = "その方法を持つ Direct2D のオブジェクトでないポインタ",
        GradientPosition = "NaN の位置の色で塗るグラデーション",
        HugeImage = "画素のバイト数が 256 MiB より大きい描画先とビットマップ",
        Interpolation = "多点の線形・立方・異方・高品質の立方の混ぜ方と、知らない番号の DrawBitmap",
        Perspective = "視点の行列を掛ける DrawBitmap",
        LongDashes = "一つの輪郭に 65536 を超える点と間を置く点線",
        NullPointer = "NULL の IID・出力先・記述",
        UnmeasuredFormat = "作れるか測っていない画素の形式",
        UnmeasuredSurface = "ビットマップにできるか測っていない結び付けと作りの面",
        UnmeasuredTarget = "測っていない描く先と、切り抜きを積んだままの描く先の切り替えと、描く先のある文脈の合わせた描画先",
        UnmeasuredOwnBitmap = "測っていない記述か画素を持つ文脈のビットマップ",
        NotSurface = "IDXGISurface でないポインタを面として渡す",
        ForeignSurface = "装置の元の Direct3D 11 の装置でない装置の面",
        ColorContext = "色の文脈 (ID2D1ColorContext) の指定",
        SurfacePixels = "DXGI の面のビットマップの画素を読み書きする方法と描く方法",
        PlainBitmapSurface = "面から作っていないビットマップの GetOptions と GetSurface",
        UnmeasuredSource = "WIC の源が、実機の答えを測っていないインターフェイスを答えた",
        UnmeasuredSupport = "IsSupported の、使い方か機能の度合いの指定と、合わせた描画先",
        UnmeasuredSharing = "測っていないビットマップの分け合い (面のビットマップ、選択肢のあるビットマップ、別の装置、違う透けの扱い、96 点でない描画先の点の数の指定無し)",
        UnmeasuredList = "測っていない描画命令の記録の使い方 (塗りと Clear の他の描画、変えた点の数や混ぜ方、DrawImage の範囲と重ね方)",
        UnmeasuredImage = "測っていない画像の範囲 (単位が DIP で 96 点でない Crop、画素の境でない Crop、空の記録)",
        UnmeasuredBounds = "測っていない図形の範囲 (端の点の外へ出る曲線と、有限でない点)",
        UnmeasuredPoint = "測っていない図形の内外判定 (曲線の近くの点、負の許容値、有限でない値)",
        UnmeasuredMeasure = "測っていない図形の面積と長さ (曲線、変換のある図形、三角形と長方形の他の面積)",
        UnmeasuredEffect = "測っていないエフェクトとその使い方 (Flood と ColorMatrix の 0 番の値と入力、そのままの DrawImage の他)",
        UnmeasuredMask = "測っていない FillOpacityMask の使い方 (単色でないブラシ、A8 と BGRA の掛けた透けの他のマスク、描く先か CPU で読むマスク、傾ける変換)",
        UnmeasuredModes = "混ぜ方か長さの単位を変えた描画先に描く方法",
        UnmeasuredOptions = "作れるか測っていない文脈とビットマップの選択肢",
        UnmeasuredInterface = "オブジェクトが答えるか測っていない IID",
        UnmeasuredText = "埋め込みビットマップで描かない文字の並び (輪郭を塗る大きさと書体、回し・傾けた変換、模した太字と斜体、横倒し、GDI の測り方の送り幅、一色でないブラシ)",
        UnpaintedFormat = "色を 1 バイトずつ持たない形式の描画先とビットマップで描く方法",
        UnmeasuredLayer = "レイヤーの中の字、有限でないか片方だけ無限の中身の範囲、単色でない不透明度のブラシ",
        CompoundShear = "描画先の変換とブラシの変換が共に傾けるビットマップのブラシの塗り",
        WideDrawing = "縁の座標が単精度の計算であふれる長方形と切り抜きと、塗れる範囲から遠い線の縁",
        WideSampling = "ビットマップか色の表の位置が固定小数点の数に入らない描画",
    }
}

impl From<sake_vector::Refusal> for D2d1Case {
    fn from(refusal: sake_vector::Refusal) -> Self {
        match refusal {
            sake_vector::Refusal::GradientPosition => D2d1Case::GradientPosition,
            sake_vector::Refusal::LongDashes => D2d1Case::LongDashes,
            sake_vector::Refusal::UnmeasuredFormat => D2d1Case::UnmeasuredFormat,
            sake_vector::Refusal::UnpaintedFormat => D2d1Case::UnpaintedFormat,
            sake_vector::Refusal::WideDrawing => D2d1Case::WideDrawing,
            sake_vector::Refusal::WideSampling => D2d1Case::WideSampling,
            sake_vector::Refusal::CompoundShear => D2d1Case::CompoundShear,
            sake_vector::Refusal::MaskHull => D2d1Case::UnmeasuredLayer,
        }
    }
}

impl From<crate::Unmeasured> for D2d1Case {
    fn from(what: crate::Unmeasured) -> Self {
        match what {
            crate::Unmeasured::Surface => D2d1Case::UnmeasuredSurface,
            crate::Unmeasured::Format => D2d1Case::UnmeasuredFormat,
            crate::Unmeasured::Options => D2d1Case::UnmeasuredOptions,
            crate::Unmeasured::Interface => D2d1Case::UnmeasuredInterface,
            crate::Unmeasured::Text => D2d1Case::UnmeasuredText,
        }
    }
}

/// D2DERR_WRONG_RESOURCE_DOMAIN。
pub const WRONG_DOMAIN: u32 = 0x8899_0015;
/// D2DERR_WRONG_FACTORY。
pub const WRONG_FACTORY: u32 = 0x8899_0012;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
