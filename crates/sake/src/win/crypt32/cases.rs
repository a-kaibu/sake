//! crypt32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// crypt32 の、扱わない使い方。
    Crypt32Case, Crypt32 {
        BytesOutsideCodePage = "コードページの文字にならないバイトを W の文字列にする CRYPT_STRING_BINARY",
        TextOutsideCodePage = "コードページに無い文字のある W の文字列",
    }
}
