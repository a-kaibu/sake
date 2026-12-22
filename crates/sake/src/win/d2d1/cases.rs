//! d2d1 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d2d1 の、扱わない使い方。
    D2d1Case, D2d1 {
        NotObject = "その方法を持つ Direct2D のオブジェクトでないポインタ",
        GradientPosition = "NaN の位置の色で塗るグラデーション",
        HiddenWindow = "見えないウィンドウの CheckWindowState",
        HugeImage = "画素のバイト数が 256 MiB より大きい描画先とビットマップ",
        LongDashes = "一つの輪郭に 65536 を超える点と間を置く点線",
        LostWindow = "無くなったウィンドウの描画先の EndDraw",
        NullPointer = "NULL の IID・出力先・記述",
        TextParams = "文字の描き方 (IDWriteRenderingParams) の指定",
        UnmeasuredFormat = "作れるか測っていない画素の形式",
        UnmeasuredSupport = "IsSupported の、使い方か機能の度合いの指定と、合わせた描画先",
        UnmeasuredInterface = "オブジェクトが答えるか測っていない IID",
        UnpaintedFormat = "色を 1 バイトずつ持たない形式の描画先とビットマップで描く方法",
        FlaggedSegments = "線の旗 (D2D1_PATH_SEGMENT) を立てた線を持つ道の縁",
        WideDrawing = "縁の座標が単精度の計算であふれる長方形と切り抜きと、塗れる範囲から遠い線の縁",
        WideSampling = "ビットマップか色の表の位置が固定小数点の数に入らない描画",
    }
}
