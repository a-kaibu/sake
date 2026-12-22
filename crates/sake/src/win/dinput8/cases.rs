//! dinput8 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dinput8 の、扱わない使い方。
    Dinput8Case, Dinput8 {
        Aggregated = "集約 (NULL でない外側の IUnknown)",
        MissingWindow = "無いウィンドウの協調レベル",
        NotDevice = "DirectInput の装置でないポインタ",
        NotInput = "IDirectInput8 でないポインタ",
        NotObject = "DirectInput のオブジェクトでないポインタ",
        NullInterfaceOut = "照会の出力先か IID が NULL",
        OtherCooperativeFlags = "DISCL_EXCLUSIVE | DISCL_FOREGROUND、DISCL_NOWINKEY、知らない旗の協調レベル",
        OtherDataFormat = "c_dfDIKeyboard でないデータの形式",
        OtherDevice = "システムのキーボードの他の装置",
        OtherEnumeration = "ゲームコントローラーのつながったものの他の EnumDevices",
        OtherInstance = "読み込んだイメージの基底でないモジュールのハンドル",
        WindowNotTop = "親か持ち主のあるウィンドウの協調レベル",
    }
}
