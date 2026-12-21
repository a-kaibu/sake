//! advapi32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// advapi32 の、扱わない使い方。
    Advapi32Case, Advapi32 {
        ClassName = "クラスの名前",
        CreateUnderNoKey = "キーでないハンドルの下に RegCreateKeyW でキーを作る",
        DeletedKeyHandle = "消したキーのハンドル",
        EmptyName = "空の名前",
        KeyNameEmptySegment = "空の区切りのあるキーの名前",
        KeyNameLeadingBackslash = "RegOpenKeyExA の他の関数の、先頭が \\ のキーの名前",
        NameOver255 = "255 文字 (A 版はバイト) を超える名前",
        NonAsciiName = "ASCII でない名前",
        NonAsciiString = "ASCII でない文字列",
        NonAsciiStringValue = "ASCII でない文字列の値",
        NonzeroOptions = "0 でない options",
        NonzeroReservedOrOptions = "0 でない reserved・options",
        OddStringBytes = "奇数のバイトの UTF-16 の REG_SZ",
        OpenedKeyEmptyName = "開いたキー (予め決まったキーでない) を空の名前で RegOpenKeyA・RegCreateKeyW に渡す",
        OtherPredefinedKey = "HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー",
        OtherValueType = "REG_SZ・REG_DWORD・REG_BINARY 以外の種類",
        PredefinedKeyEmptyName = "予め決まったキーを空の名前で開く",
        RegDwordNotFourBytes = "4 バイトでない REG_DWORD",
        Reserved = "reserved",
        ReservedClassOrTimeOut = "reserved・クラス・時刻の受け取り先",
        SecurityAttributes = "セキュリティ属性",
        SizelessOut = "大きさの無い受け取り先",
        UnmeasuredKeyRights = "その使い方の権利の無いキーのハンドル (値を書くのは測った)",
        UnmeasuredValueOrder = "値のあるキーの RegEnumValueA (値の並びを Windows で測っていない)",
        UnmeasuredWindowsSubkey = "Windows の持つキーの、中身を測っていない子",
        UnreadableArgs = "読めない引数",
        UnreadableName = "読めない名前",
        UnwritableReceiver = "書けない受け取り先",
        WindowsKeyValuesAndOrder = "Windows の持つキーの値と並び",
        Wow64KeyView = "KEY_WOW64_32KEY・KEY_WOW64_64KEY",
    }
}
