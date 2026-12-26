//! crypt32 の関数が止める、扱わない使い方。

sake::cases! {
    /// crypt32 の、扱わない使い方。
    Crypt32Case {
        TextWithoutEnd = "終わりの無い文字列",
        BytesOutsideCodePage = "コードページの文字にならないバイトを W の文字列にする CRYPT_STRING_BINARY",
        TextOutsideCodePage = "コードページに無い文字のある W の文字列",
    }
}
