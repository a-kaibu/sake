//! imagehlp の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// imagehlp の、扱わない使い方。
    ImagehlpCase, Imagehlp {
        HeaderCutShort = "検査和の欄の前で終わる像 (Windows は像の後ろを読んで落ちる)",
        OddHeaderAndLength = "奇数の番地の見出しと奇数の長さの像",
    }
}
