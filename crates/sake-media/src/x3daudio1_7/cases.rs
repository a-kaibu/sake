//! X3DAudio の関数が止める、扱わない使い方。

sake::cases! {
    /// X3DAudio の、扱わない使い方。
    X3daudioCase {
        HugeAngle = "三角関数の範囲を越える大きさの角 (チャンネルの方位・内側の角・円錐の角)",
        MaskedOff = "隠していない浮動小数点の例外",
    }
}
