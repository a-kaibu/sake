//! shell32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shell32 の、扱わない使い方。
    Shell32Case, Shell32 {
        CreateFlag = "作る指定",
        UnmeasuredFolder = "測った CSIDL_PERSONAL・CSIDL_APPDATA でないフォルダー",
        UnwritableBuffer = "書けない入れ物",
    }
}
