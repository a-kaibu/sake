//! shlwapi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// shlwapi の、扱わない使い方。
    ShlwapiCase, Shlwapi {
        AutoCompleteWithCom = "COM を初期化したスレッドの SHAutoComplete (自動補完のオブジェクトを作る)",
        BrokenText = "932 の先頭のバイトの後ろに 0x40 より小さいバイトのある文字列を探す関数",
        LastOutsideText = "文字列の外か単位の途中を指す終わりの StrRStrI",
        FdsaShape = "数が負か持てる数より多いか、持てる数があふれる FDSA の構造体",
        FdsaForeignItems = "確保したと印のある、ヒープのブロックでない配列の FDSA_Destroy (0xFFFFFFFF の他)",
        LongPath = "MAX_PATH (260 単位) を超える文字列のパスの関数",
        CopyBeyondStream = "長さを越えた位置から 0 でない数を写す、SHCreateMemStream の流れの IStream::CopyTo",
        MarshaledStream = "SHCreateMemStream の流れの IMarshal と IAgileObject (別のオブジェクトを返す)",
        NotMemoryStream = "SHCreateMemStream の流れでないポインタの、その IStream の関数",
        NullStreamOut = "NULL の出力先の、SHCreateMemStream の流れの QueryInterface・Stat・Clone",
        OtherCopyTarget = "SHCreateMemStream の流れでないか自分自身へ写す IStream::CopyTo",
        OutOfHeap = "プロセスのヒープに確保できない大きさ",
        SharedWithOtherProcess = "自分と 0 の他のプロセスの SHAllocShared・SHLockShared・SHFreeShared",
        UnknownShared = "SHAllocShared のハンドルでない値の SHLockShared・SHFreeShared と、SHLockShared の番地でない値の SHUnlockShared",
        UnmeasuredNullPath = "NULL の文字列のパスの関数 (と NULL の拡張子の PathRenameExtension)",
        UnmappableText = "1252 に無い文字か、32 ビットに収まらない長さの答えの A の URL の関数",
        UnmeasuredWeights = "結合する字か二つ以上の重みに広がる字、測っていない字の後の長音と繰り返しの印で答えの決まる StrStrI と StrRStrI",
        UnreadableStreamData = "読めない元からの SHCreateMemStream と、その流れの IStream::Write",
        UnreadablePath = "読めない文字列のパスの関数",
        UnreadableText = "読めない文字列を探す関数",
        UnwritablePath = "書き換えられない文字列のパスの関数",
        UnmeasuredAutoCompleteFlags = "SHACF_FILESYS_ONLY の他の旗の SHAutoComplete",
        UnmeasuredAutoCompleteWindow = "Edit のコントロールでないウィンドウの SHAutoComplete",
    }
}
