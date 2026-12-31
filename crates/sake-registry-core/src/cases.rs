//! レジストリの関数が止める、扱わない使い方。

sake_core::cases! {
    /// レジストリの関数の、扱わない使い方。
    RegistryCase {
        EmptyName = "空の名前",
        SecurityDescriptorSize = "RegQueryInfoKey のセキュリティ記述子の大きさ",
        ClassName = "クラスの名前",
        DeletedKeyHandle = "消したキーのハンドル",
        KeyNameEmptySegment = "空の区切りのあるキーの名前",
        KeyNameLeadingBackslash = "RegOpenKeyExA の他の関数の、先頭が \\ のキーの名前",
        NameOver255 = "255 文字 (A 版はバイト) を超える名前",
        NonAsciiName = "ASCII でない名前",
        NonAsciiString = "ASCII でない文字列",
        NonAsciiStringValue = "ASCII でない文字列の値",
        NonzeroOptions = "0 でない options",
        NonzeroReservedOrOptions = "0 でない reserved・options",
        OddStringBytes = "奇数のバイトの UTF-16 の REG_SZ",
        OtherPredefinedKey = "HKEY_CURRENT_USER・HKEY_LOCAL_MACHINE 以外の予め決まったキー",
        PredefinedKeyEmptyName = "予め決まったキーを空の名前で開く",
        Reserved = "reserved",
        SecurityAttributes = "セキュリティ属性",
        SizelessOut = "大きさの無い受け取り先",
        UnmeasuredKeyRights = "その使い方の権利の無いキーのハンドル (値を書くのは測った)",
        UnmeasuredWindowsSubkey = "Windows の持つキーの、中身を測っていない子",
        UnreadableArgs = "読めない引数",
        UnreadableName = "読めない名前",
        UnwritableReceiver = "書けない受け取り先",
        WindowsKeyValuesAndOrder = "Windows の持つキーの値と並び",
        Wow64KeyView = "KEY_WOW64_32KEY・KEY_WOW64_64KEY",
    }
}
