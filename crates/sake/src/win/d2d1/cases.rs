//! d2d1 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d2d1 の、扱わない使い方。
    D2d1Case, D2d1 {
        NotObject = "その方法を持つ Direct2D のオブジェクトでないポインタ",
        NullPointer = "NULL の IID・出力先・記述",
        TextParams = "文字の描き方 (IDWriteRenderingParams) の指定",
        UnmeasuredInterface = "オブジェクトが答えるか測っていない IID",
    }
}
