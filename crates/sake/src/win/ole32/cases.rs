//! ole32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// ole32 の、扱わない使い方。
    Ole32Case, Ole32 {
        InitCountExhausted = "尽きた初期化の回数",
        KeepOnRelease = "fDeleteOnRelease が FALSE",
        LongClassText = "256 単位より長いクラスの文字列",
        NotHeapBlock = "プロセスのヒープのブロックでない番地",
        NotMalloc = "IMalloc でないポインタ",
        NotStream = "流れでないポインタ",
        NullHglobal = "NULL の HGLOBAL (新しく確保する)",
        NullOrUnwritableOut = "NULL か書けない出力先",
        OleReservedArg = "OleInitialize の NULL でない予約の引数",
        OleUninitializeWithoutOle = "OLE を初期化していないで COM を初期化しているスレッドの OleUninitialize",
        OtherInitFlags = "測っていない CoInitializeEx の旗",
        OtherMemoryContext = "MEMCTX_TASK でない文脈",
        ReallocToZero = "ブロックの大きさ 0 への Realloc",
        ReservedGivenToEx = "CoInitializeEx の NULL でない予約の引数",
        ReservedOnUninitializedThread = "初期化していないスレッドへの NULL でない予約の引数",
        SingleOnMultiThread = "複数のスレッドのアパートメントのスレッドの CoInitialize か OleInitialize",
        UnknownClass = "sake が作り手を持たないクラス",
        OtherBlanket = "WMI の接続でない代理か、測っていない引数の CoSetProxyBlanket",
        UnmeasuredActivation = "測っていない組合せの引数の CoCreateInstance",
        UnmeasuredProgId = "測っていない ProgID (Windows の登録に有るか分からない)",
        UnreadableGuid = "読めない GUID の番地",
        UnreadableText = "読めない文字列",
        UnwritableOut = "書けない出力先",
        WmiClass = "sake の機械が答えを持たない WMI のクラス",
        WmiCredentials = "NULL でない利用者・パスワード・地域・権限・文脈か 0 でない旗の ConnectServer",
        WmiEnumerationForm = "測っていない旗か NULL でない文脈の CreateInstanceEnum",
        WmiGetForm = "NULL の値の出力先か、旗か、型と由来の出力先を渡す IWbemClassObject::Get",
        WmiInterface = "WMI のオブジェクトへの、測っていない IID か、代理の IUnknown",
        WmiNamespace = "この機械の root\\cimv2 でない名前の空間",
        WmiNextForm = "限りなく待って一つ受け取る形でない IEnumWbemClassObject::Next",
        WmiNotObject = "その種類の WMI のオブジェクトでないポインタ",
        WmiProperty = "sake の機械が答えを持たない WMI の項目",
    }
}
