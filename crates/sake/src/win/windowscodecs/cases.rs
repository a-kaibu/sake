//! windowscodecs の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// windowscodecs の、扱わない使い方。
    WindowscodecsCase, Windowscodecs {
        NotWicObject = "このインターフェイスの WIC の物でないポインタ",
        ForeignSource = "ゲストが自分で作った IWICBitmapSource",
        UnmeasuredInterface = "答えるか測っていない IID",
        UnmeasuredFormat = "WIC が知っているが、画素の並びを測っていない形式",
        CmykConversion = "CMYK と他の形式の間の変換 (色のプロファイルを使う)",
        DitheredConversion = "色の数を減らす変換のディザ",
        AlphaThreshold = "8 ビット以下の形式への変換の透明度のしきい値",
        OptimalPalette = "絵の色から選ぶパレット (WICBitmapPaletteTypeMedianCut)",
    }
}
