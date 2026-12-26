//! imagehlp の関数が止める、扱わない使い方。

sake::cases! {
    /// imagehlp の、扱わない使い方。
    ImagehlpCase {
        HeaderCutShort = "検査和の欄の前で終わる像 (Windows は像の後ろを読んで落ちる)",
        OddHeaderAndLength = "奇数の番地の見出しと奇数の長さの像",
        PrefixOutOfPath = "道筋の外で終わる区切り",
        PathOutsideCodePage = "ANSI のコードページに無い文字を持つ、見つけた道筋",
    }
}
