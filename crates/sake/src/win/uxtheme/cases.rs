//! uxtheme の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// uxtheme の、扱わない使い方。
    UxthemeCase, Uxtheme {
        FirstAppThemedAfterOthers = "uxtheme の他の関数の後の、プロセスで最初の IsAppThemed",
    }
}
