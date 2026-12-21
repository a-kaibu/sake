//! comctl32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// comctl32 の、扱わない使い方。
    Comctl32Case, Comctl32 {
        FlatWithoutVersion6 = "コモンコントロール版 6 を求める manifest の無い実行ファイルの平らなスクロールバー",
        RepeatedLaterClasses = "ICC_* のビット 8 から 13 の二度目の登録",
    }
}
