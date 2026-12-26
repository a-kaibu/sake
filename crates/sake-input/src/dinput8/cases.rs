//! dinput8 の関数が止める、扱わない使い方。

sake::cases! {
    /// dinput8 の、扱わない使い方。
    Dinput8Case {
        Aggregated = "集約 (NULL でない外側の IUnknown)",
        MissingWindow = "無いウィンドウの協調レベル",
        NotDevice = "DirectInput の装置でないポインタ",
        NotInput = "IDirectInput8 でないポインタ",
        NotObject = "DirectInput のオブジェクトでないポインタ",
        NullInterfaceOut = "照会の出力先か IID が NULL",
        OtherCooperativeFlags = "DISCL_EXCLUSIVE | DISCL_FOREGROUND の協調レベル",
        OtherDataFormat = "c_dfDIKeyboard・c_dfDIMouse でも、マウスの軸を一つだけ読む形式でもないデータの形式",
        OtherDevice = "システムのキーボードの他の装置",
        OtherEnumeration = "測っていない種類の EnumDevices",
        OtherObjectFilter = "測っていない旗の EnumObjects",
        OtherProperty = "DIPROP_BUFFERSIZE と DIPROP_AXISMODE の他のプロパティ",
        OtherPropertyTarget = "測っていない dwHow",
        OtherInstance = "読み込んだイメージの基底でないモジュールのハンドル",
    }
}
