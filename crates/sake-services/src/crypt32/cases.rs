//! crypt32 の関数が止める、扱わない使い方。

sake::cases! {
    /// crypt32 の、扱わない使い方。
    Crypt32Case {
        BytesOutsideCodePage = "コードページの文字にならないバイトを W の文字列にする CRYPT_STRING_BINARY",
        TextOutsideCodePage = "コードページに無い文字のある W の文字列",
        UnreadObject = "ファイルでない対象か dwFlags を指定した署名の関数",
        UnreadContent = "PE の埋め込みの署名でない中身を読まないと答えられない CryptQueryObject",
        UnopenableFile = "読めないファイルの CryptQueryObject",
        UnwritableOut = "書けない出力",
        UnknownHandle = "渡していないハンドル",
        UnreadParameter = "読み方を測っていない CryptMsgGetParam の種類か中身",
    }
}
