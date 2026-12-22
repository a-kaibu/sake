//! d3dx9 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3dx9 の、扱わない使い方。
    D3dx9Case, D3dx9 {
        DefinesOrInclude = "NULL でない定義の列か取り込みの口",
        NotBuffer = "ID3DXBuffer でないポインタ",
        NullInterfaceOut = "照会の出力先か IID が NULL",
        OtherFlags = "0 と D3DXSHADER_SKIPVALIDATION の他の旗 (デバッグの情報など)",
        OverlappedOut = "答えの場所と重なる入力 (実機は書いた答えの一部を入力として読み直す)",
        SingularUnproject = "逆にできない行列一つだけの逆の射影 (実機は初期化しない記憶を使う)",
        SkippedErrors = "D3DXSHADER_SKIPVALIDATION を付けた、誤りのあるシェーダー",
        UnmaskedFloats = "隠していない浮動小数点の例外",
        UnmeasuredErrors = "誤りの組み合わせ (続けて何を知らせるかを測っていない)",
        UnmeasuredSource = "測っていないシェーダーの版・命令・書き方",
        UnreadableSource = "読めないシェーダーの文",
    }
}
