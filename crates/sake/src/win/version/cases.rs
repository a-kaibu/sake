//! version の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// version の、扱わない使い方。
    VersionCase, Version {
        BrokenVersionInfo = "壊れた版の情報",
        BufferSizeMismatch = "資源より大きく全ての大きさと違う入れ物",
        TruncatingBuffer = "64 バイトより大きく資源より小さい入れ物か、W 版の資源より小さい入れ物 (Windows は木を縮めて成功する。縮め方は測っていない)",
        BufferWithoutFe2x = "印 FE2X の無い入れ物",
        EmptyOrNonAsciiValue = "空か ASCII でない文字の値",
        ExecutableWithoutResources = "資源のディレクトリの無い実行ファイル",
        InvalidName = "誤りのある名前",
        LongOrNonAsciiPath = "長いか ASCII でない道筋",
        MissingFile = "無いファイル",
        NotExecutable = "実行ファイルでないファイル",
        NotOneLanguage = "版の情報が一つの言語の一つでない実行ファイル",
        NullBuffer = "NULL の入れ物",
        UnopenableFile = "開けないファイル",
        UnreadableBuffer = "読めない入れ物",
        UnreadableVersionInfo = "読めない版の情報",
        UnwritableBuffer = "書けない入れ物",
        UnwritableHandleOut = "書けないハンドルの出力",
        UnwritableLengthOut = "書けない長さの出力",
        UnwritableValueOut = "書けない値の出力",
        ValuePosition = "値の位置",
        VersionInfoTooLarge = "大きすぎる版の情報",
        VersionSizeMismatch = "資源の大きさと長さの違う版の情報",
    }
}
