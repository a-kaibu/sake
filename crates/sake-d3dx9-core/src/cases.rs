//! d3dx9 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d3dx9 の、扱わない使い方。
    D3dx9Case {
        DefinesOrInclude = "NULL でない定義の列か取り込みの口",
        NotConstantTable = "ID3DXConstantTable でないポインタ",
        NotMatrixStack = "ID3DXMatrixStack でないポインタ",
        OtherFlags = "0 と D3DXSHADER_SKIPVALIDATION の他の旗 (デバッグの情報など)",
        OverlappedOut = "答えの場所と重なる入力 (実機は書いた答えの一部を入力として読み直す)",
        SingularUnproject = "逆にできない行列一つだけの逆の射影 (実機は初期化しない記憶を使う)",
        SkippedErrors = "D3DXSHADER_SKIPVALIDATION を付けた、誤りのあるシェーダー",
        UnmaskedFloats = "隠していない浮動小数点の例外",
        UnmeasuredConstantName = "定数の名前の、測っていない所の空白",
        UnmeasuredConstantValue = "構造体の定数への行列の番地の並びと転置、数でない型の定数に値を書く",
        UnmeasuredErrors = "誤りの組み合わせ (続けて何を知らせるかを測っていない)",
        UnmeasuredShader = "測っていないシェーダーのコード (版、壊れた定数の表)",
        UnmeasuredSource = "測っていないシェーダーの版・命令・書き方",
        UnmeasuredImage = "読み方を移していない画像 (圧縮しないか DXT の DDS と BMP と DIB と PNG と、三色か灰色の JPEG と TGA で、測った形でない物)",
        UnmeasuredPaletteChoice = "索引の面へ、大きさを変えるかパレットの無い画像から読む (索引の選び方を測っていない)",
        UnmeasuredTextureValue = "測っていないテクスチャの大きさや形式の指定",
        UnmeasuredStaging = "DEFAULT の置き場の写しが作れない",
        UnmeasuredFilter = "測っていないフィルタの旗 (誤差拡散、sRGB)",
        UnmeasuredRect = "裏返しか 4 GiB を超える読む矩形",
        UnlockableSurface = "ロックできない面への読み込み",
        UnmeasuredFileFormat = "書き方を移していない画像ファイルの形式",
        UnmeasuredSavedTexture = "平面でないか、段を取れないテクスチャの保存",
        UnmeasuredFill = "D3DXFillTexture の、面を取れないか段か大きさが 0 か段 0 より広い段",
        UnmeasuredSurfaceFormat = "直し方を測っていない画素の形式",
        UnmeasuredBlockLoad = "DXT の面へ、大きさを変えるか色抜きをするか、DXT と A8R8G8B8 でない画像から読む",
        UnreadableImage = "4 GiB を超える、読み込みを出せない、読む途中で変わった画像のファイル",
        UnreadableSource = "読めないシェーダーの文",
        UnmeasuredSurfaceCopy = "D3DXLoadSurfaceFromSurface の、測っていない置き場の組み合わせか装置の失敗",
    }
}

impl From<sake_shader::assemble::Refusal> for D3dx9Case {
    fn from(refusal: sake_shader::assemble::Refusal) -> Self {
        match refusal {
            sake_shader::assemble::Refusal::UnmeasuredErrors => Self::UnmeasuredErrors,
            sake_shader::assemble::Refusal::UnmeasuredSource => Self::UnmeasuredSource,
        }
    }
}
